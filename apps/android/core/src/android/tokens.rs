//! The way into the Google account of the person. The app asks the services of
//! Google on this phone for it, see `Tokens` in Core.kt.

use crate::log::say;
use jni::objects::{Global, JObject, JString, JValue};
use jni::{jni_sig, jni_str, Env, JavaVM};
use nodedesk_account::{Problem, Tokens, Wait};
use std::sync::Arc;

/// What the app says in place of a token if Google cannot be reached.
const NO_INTERNET: &str = "-";

#[derive(Clone)]
pub struct Services {
    vm: JavaVM,
    app: Arc<Global<JObject<'static>>>,
}

impl Services {
    /// `tokens` is the object of the app that has them.
    pub fn new(env: &Env, tokens: &JObject) -> jni::errors::Result<Self> {
        Ok(Self { vm: env.get_java_vm()?, app: Arc::new(env.new_global_ref(tokens)?) })
    }

    /// Takes seconds if Google itself has to be asked. `None` if there is none at the moment.
    fn ask(&self, email: Option<&str>, refused: Option<&str>) -> jni::errors::Result<Option<String>> {
        self.vm.attach_current_thread(|env| {
            let mut text = |text: Option<&str>| text.map_or(Ok(JString::null()), |text| env.new_string(text));
            let (email, refused) = (text(email)?, text(refused)?);
            let token = env.call_method(
                &*self.app,
                jni_str!("token"),
                jni_sig!("(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;"),
                &[JValue::Object(&email), JValue::Object(&refused)],
            )?;
            let token = env.cast_local::<JString>(token.l()?)?;
            if token.is_null() { Ok(None) } else { token.try_to_string(env).map(Some) }
        })
    }
}

impl Tokens for Services {
    fn token<'a>(&'a self, email: Option<&'a str>, refused: Option<&'a str>) -> Wait<'a, Result<String, Problem>> {
        let (this, email, refused) = (self.clone(), email.map(String::from), refused.map(String::from));
        let asking = tokio::task::spawn_blocking(move || this.ask(email.as_deref(), refused.as_deref()));
        Box::pin(async move {
            match asking.await {
                Ok(Ok(Some(token))) if token.is_empty() => Err(Problem::Ended),
                Ok(Ok(Some(token))) if token == NO_INTERNET => Err(Problem::NoInternet),
                Ok(Ok(Some(token))) => Ok(token),
                Ok(Ok(None)) => Err(Problem::Failed),
                Ok(Err(_)) | Err(_) => {
                    say("The app failed to get a token");
                    Err(Problem::Failed)
                }
            }
        })
    }

    /// Nothing is kept here. Taking back the permission would sign out the other devices too.
    fn forget(&self) {}
}
