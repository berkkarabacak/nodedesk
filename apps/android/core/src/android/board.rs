//! The clipboard of the phone, for pictures that somebody copied on the PC. Only
//! the app can put something there, see `Board` in Core.kt.

use crate::log::say;
use jni::objects::{Global, JObject, JValue};
use jni::{jni_sig, jni_str, Env, JavaVM};

pub struct Board {
    vm: JavaVM,
    app: Global<JObject<'static>>,
}

impl Board {
    /// `board` is the object of the app that has it.
    pub fn new(env: &Env, board: &JObject) -> jni::errors::Result<Self> {
        Ok(Self { vm: env.get_java_vm()?, app: env.new_global_ref(board)? })
    }

    /// Puts a picture there, as PNG. Returns whether it can be pasted now.
    pub fn put(&self, png: &[u8]) -> bool {
        let there = self.vm.attach_current_thread(|env| {
            let there = self.ask(env, png);
            if there.is_err() {
                // It must not stay behind in this thread.
                env.exception_clear();
            }
            there
        });
        there.unwrap_or_else(|_: jni::errors::Error| {
            say("The app failed to take a copied picture");
            false
        })
    }

    fn ask(&self, env: &mut Env, png: &[u8]) -> jni::errors::Result<bool> {
        let png = env.byte_array_from_slice(png)?;
        env.call_method(&self.app, jni_str!("put"), jni_sig!("([B)Z"), &[JValue::Object(&png)])?.z()
    }
}
