//! 角色包的选择与加载回报（功能清单第 12 节，换角色）。

use super::apply_rules;
use crate::command::CharacterCommand;
use crate::effect::Effect;
use crate::model::pet::CharacterStatus;
use crate::persist::is_valid_character_id;
use crate::state::AppState;

pub(super) fn handle(state: &mut AppState, cmd: CharacterCommand, fx: &mut Vec<Effect>) {
    match cmd {
        CharacterCommand::Select(id) => {
            if !is_valid_character_id(&id) {
                return;
            }
            let unchanged =
                id == state.settings.character && state.character.status == CharacterStatus::Ready;
            if unchanged {
                return;
            }
            state.settings.character.clone_from(&id);
            state.character.status = CharacterStatus::Loading;
            state.character.dir = state
                .character
                .available
                .iter()
                .find(|c| c.id == id)
                .map(|c| c.dir.clone())
                .filter(|d| !d.is_empty());
            state.editor.draft = None;
            state.editor.saving = false;
            fx.push(Effect::LoadCharacter { id });
        }
        CharacterCommand::Reload => {
            state.character.status = CharacterStatus::Loading;
            fx.extend([
                Effect::ScanCharacters,
                Effect::LoadCharacter {
                    id: state.settings.character.clone(),
                },
            ]);
        }
        CharacterCommand::OpenFolder => {
            fx.push(Effect::OpenCharacterFolder {
                id: state.settings.character.clone(),
            });
        }
        CharacterCommand::Scanned(list) => {
            state.character.dir = list
                .iter()
                .find(|c| c.id == state.settings.character)
                .map(|c| c.dir.clone())
                .filter(|d| !d.is_empty())
                .or_else(|| state.character.dir.clone());
            state.character.available = list;
        }
        CharacterCommand::Loaded {
            id,
            name,
            dir,
            expressions,
            canvas,
            custom_warning,
        } => {
            if id == state.settings.character {
                state.character.status = CharacterStatus::Ready;
                state.character.name = name;
                state.character.dir = (!dir.is_empty()).then_some(dir);
                state.character.canvas = Some(canvas);
                state.character.custom_warning = custom_warning;
                state.raw_catalog = expressions;
                apply_rules(state);
            }
        }
        CharacterCommand::LoadFailed { id, message } => {
            if id == state.settings.character {
                state.character.status = CharacterStatus::Failed(message);
            }
        }
    }
}
