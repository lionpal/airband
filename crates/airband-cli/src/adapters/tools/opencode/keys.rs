//! What OpenCode's row says that only its own code reads, by name (`airband_core::row_keys!`). What
//! every tool's row may say is `airband_core::catalog::ToolKey`.

airband_core::row_keys! {
    pub(crate) enum Row {
        CommandsFolders = "commands_folders",
        Config = "config",
        ConfigEnv = "config_env",
        ConfigHome = "config_home",
        DataEnv = "data_env",
        DataHome = "data_home",
        ProjectFolder = "project_folder",
        Record = "record",
        Service = "service",
        Settings = "settings",
        User = "user",
    }
}
