//! A conversation with Claude.

use crate::action::Action;
use crate::{Model, Problem, Service};
use anthropic::error::{ApiError, ApiErrorKind, CallError, ErrorCode};
use anthropic::types::beta::messages::{
    BetaBase64ImageSourceMediaType, BetaCacheControl, BetaComputerCursorPositionConfig, BetaComputerToolset20260801, BetaComputerToolsetConfigs,
    BetaContentBlock, BetaContentBlockParam, BetaFallbacksParam, BetaImageBlockParam, BetaMessage, BetaMessageParam,
    BetaMessageThreadParam, BetaStopReason, BetaTextBlockParam, BetaThinkingConfigAdaptive, BetaThinkingDisplayMode,
    BetaToolResultBlockParamContentItem, BetaToolUseBlock, BetaUsage, MessageCreateParams,
};
use anthropic::types::beta::AnthropicBeta;
use anthropic::types::models::ModelRetrieveParams;
use anthropic::Client;
use nodedesk_screen::Still;
use std::time::Duration;
use tokio::time::Instant;

const ADDRESS: &str = "https://api.anthropic.com";
const PROMPT: &str = include_str!("prompt.txt");
/// How long one answer may take. The library asks again if there is none.
const PATIENCE: Duration = Duration::from_secs(120);
/// The longest answer, in tokens. One step needs a small part of it.
const LONGEST: i64 = 16_000;
/// After this time the service has forgotten the conversation, and sending it all again is dear.
const FRESH: Duration = Duration::from_secs(290);
/// More pictures than this make every further step slow and dear.
const PICTURES: usize = 60;

/// What Claude says to one message.
pub struct Reply {
    /// For the person.
    pub notes: Vec<String>,
    /// What to do now, or for Claude why that cannot be done. Empty if it is the person's turn.
    pub calls: Vec<Result<Action, String>>,
}

pub struct Talk {
    client: Client,
    model: &'static Model,
    /// Everything so far, in turns. The service keeps it only for a short time.
    messages: Vec<BetaMessageParam>,
    /// How many of them the service has at the moment, and the number of the last answer in there.
    kept: Option<(usize, String)>,
    /// What goes there next.
    next: Vec<BetaContentBlockParam>,
    /// What Claude waits for.
    open: Vec<BetaToolUseBlock>,
    /// The size of the last picture of the whole screen.
    size: (u32, u32),
    /// Ask the service to keep the conversation. Otherwise everything goes there every time.
    keep: bool,
    /// Use what may be gone one day.
    extras: bool,
    used: Instant,
    pub pictures: usize,
    /// In US dollars.
    pub spent: f64,
}

/// Asks the service whether this key works for this model. It costs nothing.
pub async fn check(service: &Service) -> Result<(), Problem> {
    let answer = client(service)?.models().retrieve(ModelRetrieveParams::new(&service.model)).await;
    answer.map(drop).map_err(|error| Problem::of(&error))
}

fn client(service: &Service) -> Result<Client, Problem> {
    if service.key.trim().is_empty() {
        return Err(Problem::Key);
    }
    let web = nodedesk_account::web().and_then(|web| web.redirect(reqwest::redirect::Policy::none()).build().ok());
    let address = service.address.as_deref().unwrap_or(ADDRESS);
    let client = Client::builder().api_key(service.key.clone()).base_url(address).timeout(PATIENCE);
    // Nothing but the key can be wrong here, for example because of a letter that no key has.
    client.http_client(web.ok_or(Problem::Unreachable)?).build().map_err(|_| Problem::Key)
}

impl Talk {
    /// `before` is what was said in the conversation that this one takes the place of.
    pub fn new(service: &Service, before: &str) -> Result<Self, Problem> {
        let mut talk = Self {
            client: client(service)?,
            model: Model::of(&service.model),
            messages: vec![],
            kept: None,
            next: vec![],
            open: vec![],
            size: (1, 1),
            keep: true,
            extras: true,
            used: Instant::now(),
            pictures: 0,
            spent: 0.0,
        };
        if !before.is_empty() {
            talk.say(&format!("(This was said before. The pictures from then are gone.)\n{before}\n(Now it goes on.)"));
        }
        Ok(talk)
    }

    /// Going on with it is better than beginning again.
    pub fn is_fresh(&self) -> bool {
        self.used.elapsed() < FRESH && self.pictures < PICTURES
    }

    pub fn say(&mut self, text: &str) {
        self.next.push(BetaTextBlockParam::new(text).into());
    }

    /// Shows the whole screen.
    pub fn show(&mut self, still: Still) {
        let picture = self.picture(still, true);
        self.next.push(picture.into());
    }

    fn picture(&mut self, still: Still, whole: bool) -> BetaImageBlockParam {
        self.pictures += 1;
        if whole {
            self.size = still.size;
        }
        BetaImageBlockParam::from_bytes(still.jpeg, BetaBase64ImageSourceMediaType::Jpeg)
    }

    /// What came of the calls, in their order. Every one of them needs an answer.
    pub fn take(&mut self, results: Vec<Result<Option<Still>, String>>) {
        for (call, result) in std::mem::take(&mut self.open).into_iter().zip(results) {
            let answer = match result {
                Err(why) => call.error_result(why),
                Ok(None) => call.result("OK"),
                Ok(Some(still)) => {
                    let mut content: Vec<BetaToolResultBlockParamContentItem> = vec![];
                    // A picture that nobody asked for comes along with the last action.
                    if !matches!(call.name.as_str(), "screenshot" | "zoom") {
                        content.push("OK".into());
                    }
                    content.push(self.picture(still, call.name != "zoom").into());
                    call.result(content)
                }
            };
            self.next.push(answer.into());
        }
    }

    /// Sends what is next and waits for the answer. Whoever stops waiting can go on later.
    pub async fn think(&mut self, log: &(dyn Fn(&str) + Send + Sync)) -> Result<Reply, Problem> {
        let answer = loop {
            match self.ask().await {
                Ok(answer) => break answer,
                Err(error) => {
                    log(&format!("Helper: {}", describe(&error)));
                    if !self.gives_in(&error) {
                        return Err(Problem::of(&error));
                    }
                }
            }
        };
        self.used = Instant::now();
        self.spent += self.model.cost(&answer.usage);
        self.read(answer)
    }

    async fn ask(&self) -> Result<BetaMessage, CallError> {
        let known = self.kept.as_ref().map_or(0, |(known, _)| *known);
        let mut messages = self.messages[known..].to_vec();
        messages.push(BetaMessageParam::user(self.next.clone()));
        let mut ask = MessageCreateParams::new(self.model.id, messages, LONGEST);
        ask = ask.cache_control(BetaCacheControl::ephemeral());
        match &self.kept {
            Some((_, last)) => ask = ask.thread(BetaMessageThreadParam::continue_from(last)),
            None => {
                let without = BetaComputerCursorPositionConfig::new().enabled(false);
                let parts = BetaComputerToolsetConfigs::new().cursor_position(without);
                ask = ask.system(PROMPT).add_tool(BetaComputerToolset20260801::new().configs(parts));
                if self.keep {
                    ask = ask.thread(BetaMessageThreadParam::create());
                }
            }
        }
        if self.keep {
            ask = ask.add_beta(AnthropicBeta::MessageThreads2026_08_12);
        }
        if self.notes() {
            let thinking = BetaThinkingConfigAdaptive::new().display(BetaThinkingDisplayMode::Updates);
            ask = ask.thinking(thinking).add_beta(AnthropicBeta::ThinkingDisplayUpdates2026_08_18);
            // Another model answers if this one refuses something harmless.
            ask = ask.fallbacks(BetaFallbacksParam::Default).add_beta(AnthropicBeta::ServerSideFallback2026_07_01);
        }
        self.client.beta().messages().create(ask).await
    }

    /// The model writes its notes for the person where its thoughts would be.
    fn notes(&self) -> bool {
        self.extras && self.model.extras
    }

    /// Whether asking again in another way can help.
    fn gives_in(&mut self, error: &CallError) -> bool {
        let CallError::Api(error) = error else { return false };
        // Each of these takes something away, so there is an end to it.
        match error.error_code() {
            Some(ErrorCode::ThreadUnsupportedRequest) if self.keep => {
                (self.keep, self.kept) = (false, None);
                return true;
            }
            Some(
                ErrorCode::ThreadNotFound
                | ErrorCode::ThreadAlreadyContinued
                | ErrorCode::ThreadContinueInFlight
                | ErrorCode::ThreadFingerprintMismatch,
            ) if self.kept.is_some() => {
                self.kept = None;
                return true;
            }
            _ => {}
        }
        let odd = error.kind() == ApiErrorKind::BadRequest && Problem::of_api(error) == Problem::Other;
        if odd && self.extras {
            (self.extras, self.keep, self.kept) = (false, false, None);
            return true;
        }
        false
    }

    fn read(&mut self, answer: BetaMessage) -> Result<Reply, Problem> {
        let notes = self.notes();
        let BetaMessage { id, mut content, stop_reason, .. } = answer;
        // What a model wanted to do before it refused does not count for the one that took over.
        if let Some(last) = content.iter().rposition(|block| matches!(block, BetaContentBlock::Fallback(_))) {
            let mut n = 0;
            content.retain(|block| {
                n += 1;
                n > last || !matches!(block, BetaContentBlock::ToolUse(_))
            });
        }
        content.retain(|block| !matches!(block, BetaContentBlock::Text(text) if text.text.trim().is_empty()));
        let (mut reply, mut open) = (Reply { notes: vec![], calls: vec![] }, vec![]);
        for block in &content {
            let note = match block {
                BetaContentBlock::Text(text) => text.text.trim(),
                BetaContentBlock::Thinking(thought) if notes => thought.thinking.trim(),
                BetaContentBlock::ToolUse(call) => {
                    reply.calls.push(Action::read(&call.name, &call.input, self.size));
                    open.push(call.clone());
                    continue;
                }
                _ => continue,
            };
            if !note.is_empty() {
                reply.notes.push(note.into());
            }
        }
        let whole = match stop_reason {
            Some(BetaStopReason::Refusal) => return Err(Problem::Refused),
            Some(BetaStopReason::ToolUse) => true,
            Some(BetaStopReason::MaxTokens | BetaStopReason::ModelContextWindowExceeded) => false,
            _ => reply.calls.is_empty(),
        };
        // Half of an answer must not be carried out.
        if !whole || content.is_empty() {
            return Err(Problem::Long);
        }
        self.messages.push(BetaMessageParam::user(std::mem::take(&mut self.next)));
        self.messages.push(BetaMessageParam::assistant(content));
        self.kept = self.keep.then_some((self.messages.len(), id));
        self.open = open;
        Ok(reply)
    }
}

/// Without anything that somebody wrote.
fn describe(error: &CallError) -> String {
    match error {
        CallError::Api(error) => {
            let kind = error.error_type().map(|kind| format!(" {kind:?}")).unwrap_or_default();
            let code = error.error_code().map(|code| format!(" ({code:?})")).unwrap_or_default();
            format!("the AI service says {}{kind}{code}", error.status().as_u16())
        }
        CallError::Timeout(_) => "the AI service does not answer".into(),
        CallError::Connection(_) => "no connection to the AI service".into(),
        CallError::Decode(_) => "the AI service gave an answer that makes no sense".into(),
        _ => "the AI service could not be asked".into(),
    }
}

impl Problem {
    fn of(error: &CallError) -> Self {
        match error {
            CallError::Api(error) => Self::of_api(error),
            CallError::Timeout(_) | CallError::Connection(_) => Self::Unreachable,
            _ => Self::Other,
        }
    }

    fn of_api(error: &ApiError) -> Self {
        let says = |words: &str| error.message().is_some_and(|text| text.contains(words));
        if error.error_code() == Some(&ErrorCode::EnforcedSpendLimitReached) || says("usage limits") {
            return Self::Limit;
        }
        if says("credit balance") {
            return Self::Credit;
        }
        if says("not scoped to a workspace") {
            return Self::Scope;
        }
        match error.kind() {
            ApiErrorKind::Authentication => Self::Key,
            ApiErrorKind::PaymentRequired => Self::Credit,
            ApiErrorKind::PermissionDenied | ApiErrorKind::NotFound => Self::Model,
            ApiErrorKind::ContentTooLarge => Self::Long,
            ApiErrorKind::RateLimit
            | ApiErrorKind::RequestTimeout
            | ApiErrorKind::InternalServerError
            | ApiErrorKind::ServiceUnavailable
            | ApiErrorKind::GatewayTimeout
            | ApiErrorKind::Overloaded => Self::Busy,
            _ => Self::Other,
        }
    }
}

impl Model {
    /// About so many US dollars.
    fn cost(&self, usage: &BetaUsage) -> f64 {
        let count = |tokens: Option<i64>| tokens.unwrap_or(0).max(0) as f64;
        let input = count(Some(usage.input_tokens));
        let write = count(usage.cache_creation_input_tokens);
        let read = count(usage.cache_read_input_tokens);
        let output = count(Some(usage.output_tokens));
        let [input_price, write_price, read_price, output_price] = self.price;
        let factor = if input + write + read > 100_000.0 { self.long } else { 1.0 };
        let all = input * input_price + write * write_price + read * read_price + output * output_price;
        all * factor / 1e6
    }
}
