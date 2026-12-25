mod args;
mod man;
mod out;
mod run;
#[cfg(test)]
mod tests;

pub use args::{Cli, Cmd};
pub use man::{completions, man_page};
pub use out::Terminal;
pub use run::run;
