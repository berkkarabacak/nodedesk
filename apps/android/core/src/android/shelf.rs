//! The Downloads folder of the phone. Only the app can put something there, see
//! `Shelf` in Core.kt.

use crate::log::say;
use jni::objects::{Global, JObject, JString, JValue};
use jni::{jni_sig, jni_str, Env, JavaVM};
use nodedesk_wire::files::Target;
use std::fs::File;
use std::io::{Error, ErrorKind, Result, Write};
use std::os::fd::FromRawFd;
use std::sync::Arc;

#[derive(Clone)]
pub struct Shelf {
    vm: JavaVM,
    app: Arc<Global<JObject<'static>>>,
}

impl Shelf {
    /// `shelf` is the object of the app that has it.
    pub fn new(env: &Env, shelf: &JObject) -> jni::errors::Result<Self> {
        Ok(Self { vm: env.get_java_vm()?, app: Arc::new(env.new_global_ref(shelf)?) })
    }

    /// Asks the app for something. What it throws must not stay behind in this thread.
    fn ask<T>(&self, ask: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<T>) -> Result<T> {
        let answer = self.vm.attach_current_thread(|env| {
            let answer = ask(env, &self.app);
            if answer.is_err() {
                env.exception_clear();
            }
            answer
        });
        answer.map_err(|_: jni::errors::Error| {
            say("The app failed to do something with Downloads");
            Error::from(ErrorKind::Other)
        })
    }

    pub fn save(&self, name: &str, size: u64) -> Result<Box<dyn Target>> {
        let address = self.ask(|env, app| {
            let (name, size) = (env.new_string(name)?, JValue::Long(size.try_into().unwrap_or(i64::MAX)));
            let sig = jni_sig!("(Ljava/lang/String;J)Ljava/lang/String;");
            let address = env.call_method(app, jni_str!("create"), sig, &[JValue::Object(&name), size])?.l()?;
            text(env, address)
        })?;
        // From here on, dropping it cleans up.
        let mut paper = Paper { shelf: self.clone(), address: address.ok_or(ErrorKind::Other)?, file: None, done: false };
        let file = self.ask(|env, app| {
            let address = env.new_string(&paper.address)?;
            env.call_method(app, jni_str!("open"), jni_sig!("(Ljava/lang/String;)I"), &[JValue::Object(&address)])?.i()
        })?;
        if file < 0 {
            return Err(ErrorKind::Other.into());
        }
        // SAFETY: the app has let go of this open file, so nobody else closes it.
        paper.file = Some(unsafe { File::from_raw_fd(file) });
        Ok(Box::new(paper))
    }
}

fn text(env: &mut Env, text: JObject) -> jni::errors::Result<Option<String>> {
    let text = env.cast_local::<JString>(text)?;
    if text.is_null() { Ok(None) } else { text.try_to_string(env).map(Some) }
}

/// A file in Downloads that nobody else sees before it is complete.
struct Paper {
    shelf: Shelf,
    address: String,
    file: Option<File>,
    done: bool,
}

impl Target for Paper {
    fn write(&mut self, data: &[u8]) -> Result<()> {
        self.file.as_mut().ok_or(ErrorKind::NotFound)?.write_all(data)
    }

    fn finish(mut self: Box<Self>) -> Result<String> {
        self.file = None;
        let name = self.shelf.ask(|env, app| {
            let address = env.new_string(&self.address)?;
            let sig = jni_sig!("(Ljava/lang/String;)Ljava/lang/String;");
            let name = env.call_method(app, jni_str!("finish"), sig, &[JValue::Object(&address)])?.l()?;
            text(env, name)
        })?;
        self.done = name.is_some();
        name.ok_or(ErrorKind::Other.into())
    }
}

impl Drop for Paper {
    fn drop(&mut self) {
        self.file = None;
        if !self.done {
            let gone = self.shelf.ask(|env, app| {
                let address = env.new_string(&self.address)?;
                let sig = jni_sig!("(Ljava/lang/String;)V");
                env.call_method(app, jni_str!("delete"), sig, &[JValue::Object(&address)]).map(drop)
            });
            gone.ok();
        }
    }
}
