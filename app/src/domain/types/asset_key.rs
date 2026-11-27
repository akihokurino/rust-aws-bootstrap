use crate::domain::types::string::impl_len_restricted_string_model;
use crate::domain::user;

impl_len_restricted_string_model!(AssetKey, "S3キー", 1, 255);
impl AssetKey {
    pub fn is_owned_by(&self, user_id: &user::Id) -> bool {
        let mut segments = self.0.splitn(3, '/');
        let (Some("asset" | "tmp"), Some(owner), Some(path)) =
            (segments.next(), segments.next(), segments.next())
        else {
            return false;
        };

        !owner.is_empty()
            && owner == user_id.as_str()
            && !self.0.contains(['\\', '?', '#', '%'])
            && !self.0.chars().any(char::is_control)
            && !matches!(owner, "." | "..")
            && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
    }

    pub fn asset_key(user_id: user::Id, file_name: String) -> Self {
        Self(format!("asset/{}/{}", user_id.as_str(), file_name))
    }
    pub fn temp_key(user_id: user::Id, file_name: String) -> Self {
        Self(format!("tmp/{}/{}", user_id.as_str(), file_name))
    }
}
