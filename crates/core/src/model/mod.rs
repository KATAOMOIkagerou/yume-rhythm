//! 各业务领域的子状态。每个子状态只管自己的规则，跨领域的协调写在 `update`。

pub mod audio;
pub mod char_editor;
pub mod editor;
pub mod events;
pub mod expr_rules;
pub mod expression;
pub mod pet;
pub mod settings;
pub mod shortcuts;
pub mod theme;
#[cfg(test)]
mod theme_tests;
pub mod timer;
pub mod todo;
pub mod todo_md;
