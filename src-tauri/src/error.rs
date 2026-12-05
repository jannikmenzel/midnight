pub use mid_core::error::*;

pub trait Context<T> {
    fn ctx(self, what: &str) -> AppResult<T>;
}

impl<T, E: std::fmt::Display> Context<T> for Result<T, E> {
    fn ctx(self, what: &str) -> AppResult<T> {
        self.map_err(|e| AppError::Msg(format!("{what}: {e}")))
    }
}
