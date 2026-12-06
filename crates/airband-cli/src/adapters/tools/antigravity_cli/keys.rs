//! What Antigravity CLI's row says that only its own code reads, by name (`airband_core::row_keys!`). What
//! every tool's row may say is `airband_core::catalog::ToolKey`.

airband_core::row_keys! {
    pub(crate) enum Row {
        Brain = "brain",
        BuiltinFolder = "builtin_folder",
        ConfigFolder = "config_folder",
        Conversations = "conversations",
        CustomizationFolders = "customization_folders",
        HooksEntry = "hooks_entry",
        HooksFile = "hooks_file",
        LastConversations = "last_conversations",
        PluginsFolder = "plugins_folder",
        Presence = "presence",
        PresenceLock = "presence_lock",
        SkillsFolder = "skills_folder",
        Summaries = "summaries",
        Transcript = "transcript",
    }
}
