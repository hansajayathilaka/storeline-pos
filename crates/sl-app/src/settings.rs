//! F02 settings: the catalogue (defaults, types, validation) lives in
//! `sl-domain::settings`; the `settings` table holds overrides only (D-4).

use crate::app::{App, Diff};
use crate::ctx::{Actor, Ctx};
use crate::error::{AppError, AppResult};
use crate::ports::Tx;
use serde_json::{Value, json};
use sl_contract::dto::{
    Empty, FieldError, SettingDef, SettingType, SettingsResponse, SettingsUpdateRequest,
};
use sl_contract::permissions::{SETTINGS_EDIT, SETTINGS_OWNER_ONLY, SETTINGS_VIEW};
use sl_domain::settings::{SETTINGS, SettingKey, SettingSpec, SettingValue, SettingsError};
use std::collections::HashMap;

fn contract_type(spec: &SettingSpec) -> SettingType {
    use sl_domain::settings::SettingType as D;
    match spec.ty {
        D::Enum => SettingType::Enum,
        D::Pct => SettingType::Pct,
        D::Int { .. } => SettingType::Int,
        D::Bool => SettingType::Bool,
        D::IntList => SettingType::IntList,
        D::PriceCodeKey => SettingType::PriceCodeKey,
        D::Time => SettingType::Time,
        D::Text => SettingType::Text,
        D::Folder => SettingType::Folder,
    }
}

fn to_json(value: SettingValue<'_>) -> Value {
    match value {
        SettingValue::Str(s) => json!(s),
        SettingValue::Int(i) => json!(i),
        SettingValue::Bool(b) => json!(b),
        SettingValue::IntList(l) => json!(l),
    }
}

/// Validate a JSON value against the catalogue entry (F02-FR-003).
pub(crate) fn validate_json(spec: &SettingSpec, value: &Value) -> Result<(), SettingsError> {
    use sl_domain::settings::SettingType as D;
    // A value of the wrong JSON type is validated as a mismatching variant, so
    // the error is the setting's own typed error.
    let fallback = || spec.validate(SettingValue::Int(i64::MIN));
    match spec.ty {
        D::Enum | D::PriceCodeKey | D::Time | D::Text | D::Folder => match value.as_str() {
            Some(s) => spec.validate(SettingValue::Str(s)),
            None => fallback(),
        },
        D::Pct | D::Int { .. } => match value.as_i64() {
            Some(i) => spec.validate(SettingValue::Int(i)),
            None => spec.validate(SettingValue::Bool(false)),
        },
        D::Bool => match value.as_bool() {
            Some(b) => spec.validate(SettingValue::Bool(b)),
            None => spec.validate(SettingValue::Int(0)),
        },
        D::IntList => {
            let list: Option<Vec<i64>> = value
                .as_array()
                .and_then(|a| a.iter().map(Value::as_i64).collect());
            match list {
                Some(l) => spec.validate(SettingValue::IntList(&l)),
                None => spec.validate(SettingValue::IntList(&[])),
            }
        }
    }
}

/// Current value of every setting: the stored override when it still
/// validates, otherwise the catalogue default.
pub(crate) fn current_values(overrides: &[(String, String)]) -> HashMap<&'static str, Value> {
    let stored: HashMap<&str, &str> = overrides
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    SETTINGS
        .iter()
        .map(|spec| {
            let value = stored
                .get(spec.key)
                .and_then(|json| serde_json::from_str::<Value>(json).ok())
                .filter(|v| validate_json(spec, v).is_ok())
                .unwrap_or_else(|| to_json(spec.default));
            (spec.key, value)
        })
        .collect()
}

/// F02-FR-008: whether a module switch (`modules.*`) is on. The default is on.
pub(crate) fn module_enabled(tx: &dyn Tx, module: SettingKey) -> AppResult<bool> {
    let overrides = tx.settings().overrides()?;
    Ok(current_values(&overrides)
        .get(module.key())
        .and_then(Value::as_bool)
        .unwrap_or(true))
}

/// F02-FR-008: refuses a new record of a module that is switched off.
pub(crate) fn require_module(tx: &dyn Tx, module: SettingKey, message: &str) -> AppResult<()> {
    if module_enabled(tx, module)? {
        return Ok(());
    }
    Err(AppError::invalid(module.key(), "MODULE_DISABLED", message))
}

fn def(spec: &SettingSpec, value: Value) -> SettingDef {
    let (min, max) = match spec.ty {
        sl_domain::settings::SettingType::Int { min, max } => (Some(min), Some(max)),
        sl_domain::settings::SettingType::Pct => (Some(0), Some(10_000)),
        _ => (None, None),
    };
    SettingDef {
        key: spec.key.to_string(),
        module: spec.module.to_string(),
        setting_type: contract_type(spec),
        value,
        default: to_json(spec.default),
        options: spec.options.iter().map(|o| (*o).to_string()).collect(),
        min,
        max,
        description_key: format!("setting.{}", spec.key),
        owner_only: spec.owner_only,
    }
}

/// The current `labels.price_code_key` value (override or default). Services
/// that encode prices read it directly; only the Owner can view or change it
/// (F14-FR-005).
pub(crate) fn price_code_key_value(overrides: &[(String, String)]) -> String {
    current_values(overrides)
        .get("labels.price_code_key")
        .and_then(|v| v.as_str())
        .unwrap_or("BTUSHARIDK")
        .to_string()
}

/// The settings `actor` may read: owner-only keys need `settings.owner_only`
/// (F02-AC-003).
pub(crate) fn visible_settings(overrides: &[(String, String)], actor: &Actor) -> Vec<SettingDef> {
    let mut values = current_values(overrides);
    SETTINGS
        .iter()
        .filter(|spec| !spec.owner_only || actor.allows(SETTINGS_OWNER_ONLY))
        .map(|spec| def(spec, values.remove(spec.key).unwrap_or(Value::Null)))
        .collect()
}

impl App {
    /// F02-FR-003. `FORBIDDEN` without `settings.view` (F01-AC-002).
    pub fn settings_get_all(&self, ctx: &Ctx, _req: Empty) -> AppResult<SettingsResponse> {
        let actor = self.authorize(ctx, Some(SETTINGS_VIEW))?;
        let overrides = self.read(|tx| tx.settings().overrides())?;
        Ok(SettingsResponse {
            settings: visible_settings(&overrides, &actor),
        })
    }

    /// F02-FR-003/006: validate every value, save the changed ones and audit
    /// each change with its old and new value.
    pub fn settings_update(
        &self,
        ctx: &Ctx,
        req: SettingsUpdateRequest,
    ) -> AppResult<SettingsResponse> {
        let actor = self.authorize(ctx, Some(SETTINGS_EDIT))?;
        let mut errors = Vec::new();
        let mut changes = Vec::new();
        for v in &req.values {
            let Some(key) = SettingKey::from_key(&v.key) else {
                errors.push(FieldError {
                    field: v.key.clone(),
                    line_no: None,
                    code: "UNKNOWN_SETTING".into(),
                    message: format!("`{}` is not a setting", v.key),
                });
                continue;
            };
            let spec = key.spec();
            if spec.owner_only && !actor.allows(SETTINGS_OWNER_ONLY) {
                return Err(AppError::forbidden(format!(
                    "Only the Owner can change `{}`",
                    spec.key
                )));
            }
            match validate_json(spec, &v.value) {
                Ok(()) => changes.push((spec, v.value.clone())),
                Err(e) => errors.push(FieldError {
                    field: v.key.clone(),
                    line_no: None,
                    code: "INVALID_SETTING".into(),
                    message: e.to_string(),
                }),
            }
        }
        if !errors.is_empty() {
            return Err(AppError::fields(errors));
        }

        let at = self.now_iso();
        self.write(|tx| {
            let current = current_values(&tx.settings().overrides()?);
            for (spec, value) in &changes {
                let old = current.get(spec.key).cloned().unwrap_or(Value::Null);
                if &old == value {
                    continue;
                }
                tx.settings()
                    .upsert(spec.key, &value.to_string(), &at, actor.user_id)?;
                let mut diff = Diff::default();
                diff.field(spec.key, &old, value);
                let mut rec = self.audit_record(ctx, actor.user_id, "setting.changed", "setting");
                rec.entity_code = Some(spec.key.to_string());
                rec.summary = Some(format!("Setting {} changed", spec.key));
                rec.diff_json = diff.to_json();
                tx.audit().insert(&rec)?;
            }
            Ok(())
        })?;
        self.settings_get_all(ctx, Empty {})
    }
}
