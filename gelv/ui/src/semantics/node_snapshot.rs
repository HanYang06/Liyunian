//! semantics 的子模块（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

impl NodeSnapshot {
    /// 构建一个节点的 JSON 中间表示（字段顺序即 v1 契约顺序）。
    pub(super) fn to_json_tree(&self) -> Json {
        let states = &self.states;
        let states_json = Json::Inline(vec![
            ("focused", Json::Bool(states.focused)),
            ("disabled", Json::Bool(states.disabled)),
            ("selected", optional_bool(states.selected)),
            ("checked", optional_toggle(states.checked)),
            ("pressed", optional_toggle(states.pressed)),
            ("expanded", optional_bool(states.expanded)),
            ("required", Json::Bool(states.required)),
            ("invalid", Json::Bool(states.invalid)),
            ("modal", Json::Bool(states.modal)),
            ("read_only", Json::Bool(states.read_only)),
            ("busy", Json::Bool(states.busy)),
            ("multiselectable", Json::Bool(states.multiselectable)),
            ("live", Json::Text(states.live.as_str().to_owned())),
        ]);
        let bounds_json = self.bounds.map_or(Json::Null, |bounds| {
            Json::Inline(vec![
                ("x", Json::Float(bounds.x)),
                ("y", Json::Float(bounds.y)),
                ("width", Json::Float(bounds.width)),
                ("height", Json::Float(bounds.height)),
            ])
        });
        let collection_json = self.collection.map_or(Json::Null, |collection| {
            Json::Inline(vec![
                ("total", Json::Unsigned(collection.total)),
                ("index", collection.index.map_or(Json::Null, Json::Unsigned)),
            ])
        });
        let range_json = self.range.map_or(Json::Null, |range| {
            Json::Inline(vec![
                ("value", range.value.map_or(Json::Null, Json::Float)),
                ("min", Json::Float(range.min)),
                ("max", Json::Float(range.max)),
                ("step", range.step.map_or(Json::Null, Json::Float)),
            ])
        });
        let actions_json = self
            .actions
            .iter()
            .map(|action| Json::Text(action.as_str().to_owned()))
            .collect();
        Json::Object(vec![
            ("id", Json::Text(self.id.0.clone())),
            ("role", Json::Text(self.role.as_str().to_owned())),
            ("parent", optional_id(self.parent.as_ref())),
            ("name", optional_text(self.name.as_deref())),
            ("description", optional_text(self.description.as_deref())),
            ("help", optional_text(self.help.as_deref())),
            ("value", optional_text(self.value.as_deref())),
            ("states", states_json),
            ("actions", Json::Array(actions_json)),
            ("bounds", bounds_json),
            ("collection", collection_json),
            ("range", range_json),
            (
                "level",
                self.level
                    .map_or(Json::Null, |level| Json::Unsigned(usize::from(level))),
            ),
            ("labelled_by", optional_id(self.labelled_by.as_ref())),
            ("described_by", id_array(&self.described_by)),
            ("error_message", optional_id(self.error_message.as_ref())),
            ("controls", id_array(&self.controls)),
            ("children", id_array(&self.children)),
            ("accessible", Json::Bool(self.accessible)),
        ])
    }
}
