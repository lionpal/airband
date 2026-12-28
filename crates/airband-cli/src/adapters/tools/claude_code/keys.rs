//! What Claude Code's row says that only its own code reads, by name (`airband_core::row_keys!`). What
//! every tool's row may say is `airband_core::catalog::ToolKey`.

airband_core::row_keys! {
    pub(crate) enum Row {
        AccountEmail = "account_email",
        AccountFile = "account_file",
        AccountRecord = "account_record",
        AccountSeed = "account_seed",
        ArtifactLink = "artifact_link",
        CommandsAsk = "commands_ask",
        CommandsFolder = "commands_folder",
        CredentialsEnv = "credentials_env",
        CredentialsFile = "credentials_file",
        EntryEnv = "entry_env",
        HeadlessEntry = "headless_entry",
        HelperTasks = "helper_tasks",
        HooksSince = "hooks_since",
        HooksFile = "hooks_file",
        InboxEnv = "inbox_env",
        InboxScheme = "inbox_scheme",
        InboxTokenEnv = "inbox_token_env",
        KeychainService = "keychain_service",
        LoginKey = "login_key",
        PidEnv = "pid_env",
        PluginManifest = "plugin_manifest",
        PluginsInstalled = "plugins_installed",
        ProjectFolder = "project_folder",
        Projects = "projects",
        ServerTool = "server_tool",
        SessionEntry = "session_entry",
        SessionKind = "session_kind",
        SessionKinds = "session_kinds",
        Sessions = "sessions",
        SignIn = "sign_in",
        SkillsFolder = "skills_folder",
        SubagentTranscript = "subagent_transcript",
    }
}
