//! 原始层引用扫描：只找出「引用目标不在必需角色清单里」的改名残留。
//!
//! 引用的合法性、前向/后向解析、成环与类型错误一律由 `TokenStore::prepare` 判定，本模块不重复
//! 实现那套语义。这里做的是清单层的改名残留检查：任何 `$ref` / `var()` 目标只要落在语义族命名
//! 空间（如 `color.*`）里，就必须是清单登记过的角色。这样即使某个别名 token 没有被 demand，旧的
//! 角色名也会在改动后立刻暴露。复合值（`RawValue::Typed`）字段里的引用同样按字段路径扫描：
//! CSS 的 `elevation(... surface: var(--color-bg-raised))` 与 JSON 的 `"surface": { "$ref": ... }` 对应
//! `$.surface`，阴影层里的颜色引用对应 `$.shadow[0].color`。

use std::collections::BTreeMap;
use std::fmt;
use std::fmt::Write as _;

use gelv_token::RawValue;

use crate::raw::RawEntry;
use crate::role::{RoleFamily, RoleInventory};

/// 改名残留检查发现的问题。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReferenceIssue {
    /// 引用目标落在语义族命名空间里，但不在角色清单中：多半是角色改名后的残留。
    UnknownRoleTarget {
        /// 引用出现在哪个 token 的原始值里。
        key: String,
        /// 引用目标。
        target: String,
        /// 引用出现在原始值里的路径：`$` 表示值本身，`$.shadow[0].color` 表示复合值或列表里的嵌套字段。
        path: String,
        /// 声明该 token 的源标识。
        source: String,
    },
}

impl fmt::Display for ReferenceIssue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownRoleTarget {
                key,
                target,
                path,
                source,
            } => write!(
                formatter,
                "`{key}` 的 `{path}` 引用了 `{target}`，但它不是角色清单里的语义角色（源 {source}）；可能是角色改名后的残留，或引用了未登记的角色"
            ),
        }
    }
}

/// 改名残留检查的结构化报告。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReferenceReport {
    // 扫描过的引用出现次数。
    checked: usize,
    // 发现的问题，按 (key, path, target) 排序。
    issues: Vec<ReferenceIssue>,
}

impl ReferenceReport {
    /// 扫描过的引用出现次数（含顶层与嵌套在列表、映射、复合值字段里的引用）。
    #[must_use]
    pub fn checked(&self) -> usize {
        self.checked
    }

    /// 发现的问题。
    #[must_use]
    pub fn issues(&self) -> &[ReferenceIssue] {
        &self.issues
    }

    /// 没有任何残留问题。
    #[must_use]
    pub fn is_ok(&self) -> bool {
        self.issues.is_empty()
    }
}

impl fmt::Display for ReferenceReport {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.issues.is_empty() {
            return write!(
                formatter,
                "引用残留检查通过（扫描 {} 条引用）",
                self.checked
            );
        }
        write!(
            formatter,
            "引用残留检查失败（扫描 {} 条引用，{} 项问题）",
            self.checked,
            self.issues.len()
        )?;
        for issue in &self.issues {
            write!(formatter, "\n  - {issue}")?;
        }
        Ok(())
    }
}

impl std::error::Error for ReferenceReport {}

/// 扫描合并后的全部原始条目，检查语义族命名空间里的引用目标都是清单登记过的角色。
pub(crate) fn scan_references(
    entries: &BTreeMap<String, RawEntry>,
    inventory: &RoleInventory,
) -> ReferenceReport {
    let mut checked = 0;
    let mut issues = Vec::new();
    for (key, entry) in entries {
        let mut path = String::from("$");
        scan_value(&entry.value, &mut path, &mut |target, path| {
            checked += 1;
            // 只检查语义族命名空间；`palette.*` 等原料引用的合法性交给 `TokenStore`。
            let root = target.split('.').next().unwrap_or_default();
            if RoleFamily::from_root(root).is_some() && inventory.get(target).is_none() {
                issues.push(ReferenceIssue::UnknownRoleTarget {
                    key: key.clone(),
                    target: target.to_owned(),
                    path: path.to_owned(),
                    source: entry.source.clone(),
                });
            }
        });
    }
    issues.sort_by(|left, right| match (left, right) {
        (
            ReferenceIssue::UnknownRoleTarget {
                key: left_key,
                target: left_target,
                path: left_path,
                ..
            },
            ReferenceIssue::UnknownRoleTarget {
                key: right_key,
                target: right_target,
                path: right_path,
                ..
            },
        ) => left_key
            .cmp(right_key)
            .then_with(|| left_path.cmp(right_path))
            .then_with(|| left_target.cmp(right_target)),
    });
    ReferenceReport { checked, issues }
}

/// 深度优先遍历原始值里的全部引用（顶层引用、列表元素、映射与带类型复合值字段里的引用）。
fn scan_value(value: &RawValue, path: &mut String, visit: &mut impl FnMut(&str, &str)) {
    match value {
        RawValue::Ref(target) => visit(target, path),
        // 复合值字段与普通映射一样按 `$.field` 继续向下走；类型标签本身不是 token key。
        RawValue::Map(map) | RawValue::Typed { fields: map, .. } => {
            for (field, child) in map {
                let saved = path.len();
                path.push('.');
                path.push_str(field);
                scan_value(child, path, visit);
                path.truncate(saved);
            }
        }
        RawValue::List(items) => {
            for (index, item) in items.iter().enumerate() {
                let saved = path.len();
                let _ = write!(path, "[{index}]");
                scan_value(item, path, visit);
                path.truncate(saved);
            }
        }
        RawValue::Bool(_) | RawValue::Number(_) | RawValue::String(_) => {}
    }
}
