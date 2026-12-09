//! Exit codes are part of the machine contract (`cadre prime`, README).

pub const FAILED: i32 = 1;
pub const USAGE: i32 = 2;
pub const NO_AGENTS: i32 = 3;
pub const QUORUM: i32 = 4;
pub const TIE: i32 = 5;
pub const TIMEOUT: i32 = 6;
pub const CHECKS_FAILED: i32 = 7;
pub const CANCELLED: i32 = 130;

#[derive(Debug)]
pub struct Exit {
    pub code: i32,
    pub message: String,
}

impl std::fmt::Display for Exit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Exit {}

pub fn exit(code: i32, message: impl Into<String>) -> anyhow::Error {
    Exit {
        code,
        message: message.into(),
    }
    .into()
}

pub fn classify(e: &anyhow::Error) -> (i32, String) {
    match e.downcast_ref::<Exit>() {
        Some(x) => (x.code, x.message.clone()),
        None => (FAILED, format!("{e:#}")),
    }
}
