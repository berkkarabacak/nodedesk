//! Stands in for everything on platforms other than Windows.

pub mod awake {
    #[derive(Default)]
    pub struct Awake {}

    impl Awake {
        pub fn new() -> Self {
            Self {}
        }

        pub fn set(&self, _wanted: bool, _session: bool) {}

        pub fn busy(&self, _on: bool) {}
    }
}

pub mod quick {
    #[derive(Default)]
    pub struct Quick {}

    impl Quick {
        pub fn new() -> Self {
            Self {}
        }
    }
}

pub mod cards {
    pub fn wakers() -> Vec<String> {
        vec![]
    }
}

pub mod marked {
    pub fn marked() -> Vec<std::path::PathBuf> {
        vec![]
    }
}

pub mod pasted {
    use nodedesk_wire::files::Target;
    use nodedesk_wire::Entry;

    pub type Fetch = Box<dyn Fn(u32, Box<dyn Target>) + Send + Sync>;

    pub struct Promise {}

    impl Promise {
        pub fn make(_files: Vec<Entry>, _fetch: Fetch) -> Option<Self> {
            None
        }
    }
}

pub mod clipboard {
    pub use crate::Copied;

    #[derive(Default)]
    pub struct Watch {}

    impl Watch {
        pub fn new() -> Self {
            Self {}
        }

        pub fn changed(&mut self) -> Option<Copied> {
            None
        }

        pub fn skip(&mut self) {}

        pub fn set(&mut self, _text: &str) -> Result<(), String> {
            Err("not supported here".into())
        }

        pub fn set_picture(&mut self, _png: Vec<u8>, done: impl FnOnce(bool) + Send + 'static) {
            done(false);
        }
    }
}

pub mod controls {
    use nodedesk_wire::{Input, ToViewer};

    pub fn stir() {}

    pub struct Controls {}

    impl Controls {
        pub fn new(_display: u32) -> Self {
            Self {}
        }

        pub fn reach_all(&mut self) {}

        pub fn person_acts(&mut self, _person: bool) {}

        pub fn show(&mut self, _display: u32) {}

        pub fn news(&mut self) -> Option<ToViewer> {
            None
        }

        pub fn lines(&mut self) -> Vec<&'static str> {
            vec![]
        }

        pub fn apply(&mut self, _input: &Input) {}

        pub fn hit(&self) -> Option<(i32, i32)> {
            None
        }

        pub fn write(&mut self, _text: &str, _go_on: &dyn Fn() -> bool) {}

        pub fn release(&mut self) {}
    }
}

pub mod cursor {
    use nodedesk_wire::ToViewer;

    pub struct Watch {}

    impl Watch {
        pub fn new(_display: u32) -> Self {
            Self {}
        }

        pub fn show(&mut self, _display: u32) {}

        pub fn look(&mut self) -> Vec<ToViewer> {
            vec![]
        }
    }
}

pub mod dark {
    pub struct Dark(());

    impl Dark {
        pub fn begin() -> Option<Self> {
            None
        }

        pub fn holds(&self) -> bool {
            false
        }
    }
}

pub mod fit {
    use std::path::Path;

    pub fn exact(room: (u32, u32), _dots: u32) -> ((u32, u32), u32) {
        (room, 100)
    }

    pub fn knows(_display: u32, _size: (u32, u32)) -> bool {
        true
    }

    #[derive(Debug, Clone, PartialEq)]
    pub struct Wish {
        pub who: String,
        pub room: (u32, u32),
        pub dots: u32,
        pub size: Option<(u32, u32)>,
        pub scale: Option<u32>,
    }

    #[derive(Debug, Clone, PartialEq, Default)]
    pub struct Shape {
        pub size: (u32, u32),
        pub scale: u32,
        pub sizes: Vec<(u32, u32)>,
        pub scales: Vec<u32>,
    }

    #[derive(Debug, PartialEq)]
    pub enum Refused {
        Taken,
        Not(&'static str),
    }

    pub struct Fit(());

    impl Fit {
        pub fn begin(_file: &Path, _display: u32, _wish: &Wish) -> Result<(Self, Shape), Refused> {
            Err(Refused::Not("only Windows can do that"))
        }

        pub fn change(&self, _wish: &Wish) -> Result<Shape, Refused> {
            Err(Refused::Taken)
        }

        pub fn end(self) {}
    }

    pub fn mend(_file: &Path) {}
}

pub mod desk {
    pub fn locked() -> bool {
        false
    }

    pub fn lid_closed() -> Option<bool> {
        None
    }

    pub fn plugged_in() -> bool {
        true
    }

    pub fn lid_sleeps() -> bool {
        false
    }

    pub fn stay_on_with_lid_closed() -> Result<(), String> {
        Err("not supported here".into())
    }
}

pub mod field {
    use nodedesk_wire::{Input, ToViewer};

    pub struct Watch {}

    impl Watch {
        pub fn new(_display: u32) -> Self {
            Self {}
        }

        pub fn show(&mut self, _display: u32) {}

        pub fn clicked(&mut self, _place: (i32, i32), _at: u32) {}

        pub fn after(&mut self, _input: &Input, _person: bool) {}

        pub fn forget(&mut self) {}

        pub fn news(&mut self) -> Option<ToViewer> {
            None
        }
    }
}

pub mod thing {
    pub fn thing(_display: u32, _place: Option<(u16, u16)>) -> Option<crate::Thing> {
        None
    }
}

pub mod check {
    use nodedesk_wire::{SoundDevice, SoundKind};

    pub struct Check {
        _here: std::marker::PhantomData<*const ()>,
    }

    impl Check {
        pub fn begin() -> Result<Self, String> {
            Err("not supported here".into())
        }

        pub fn devices(&mut self) -> (Vec<SoundDevice>, Vec<SoundDevice>) {
            (vec![], vec![])
        }

        pub fn levels(&mut self) -> (u8, u8) {
            (0, 0)
        }
    }

    pub fn choose(_kind: SoundKind, _id: &str) -> Result<(), String> {
        Err("not supported here".into())
    }

    pub fn chime() {}
}

pub mod sound {
    use nodedesk_wire::{SoundFormat, SoundPacket};
    use std::time::Duration;

    pub struct Sound {
        _here: std::marker::PhantomData<*const ()>,
    }

    impl Sound {
        pub fn open() -> Result<Self, String> {
            Err("not supported here".into())
        }

        pub fn format(&self) -> SoundFormat {
            SoundFormat { rate: 48_000, channels: 2, config: String::new() }
        }

        pub fn next(&mut self, _wait: Duration) -> Result<Option<SoundPacket>, String> {
            Ok(None)
        }
    }
}

pub mod voice {
    use std::path::Path;

    pub struct Voice {
        _here: std::marker::PhantomData<*const ()>,
    }

    impl Voice {
        pub fn open(_rate: u32, _file: &Path) -> Result<Self, String> {
            Err("not supported here".into())
        }

        pub fn play(&mut self, _samples: &[i16]) -> Result<(), String> {
            Ok(())
        }
    }

    pub fn available() -> bool {
        false
    }

    pub fn mend(_file: &Path) {}
}

pub mod keeper {
    pub fn keeper() -> bool {
        false
    }
}

pub mod quiet {
    use std::path::Path;

    pub struct Quiet(());

    impl Quiet {
        pub fn begin(_file: &Path) -> Self {
            Self(())
        }

        pub fn look(&self) -> Result<(), String> {
            Ok(())
        }
    }

    pub fn mend(_file: &Path) {}
}

pub mod cable {
    use nodedesk_wire::Cable;
    use std::path::Path;

    pub fn possible(_program: &Path) -> bool {
        false
    }

    pub fn set_up(_program: &Path) -> (Cable, &'static str) {
        (Cable::Failed, "not supported here")
    }
}

pub mod speech {
    use std::path::Path;

    pub enum Heard {
        Ready,
        Perhaps(String),
        Sure(String),
        End(Option<String>),
    }

    pub struct Speech(());

    impl Speech {
        pub fn begin(_folder: &Path, _language: &str, _heard: impl Fn(Heard) + Send + 'static) -> Result<Self, String> {
            Err("not supported here".into())
        }

        pub fn hear(&mut self, _samples: &[i16]) {}

        pub fn finish(&mut self) {}
    }

    pub fn languages(_folder: &Path) -> Vec<String> {
        vec![]
    }
}
