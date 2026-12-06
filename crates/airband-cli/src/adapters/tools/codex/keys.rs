//! What Codex's row says that only its own code reads, by name (`airband_core::row_keys!`). What
//! every tool's row may say is `airband_core::catalog::ToolKey`.

airband_core::row_keys! {
    pub(crate) enum Row {
        AgentsSkills = "agents_skills",
        ControlSocket = "control_socket",
        Deliver = "deliver",
        HooksFile = "hooks_file",
        Modes = "modes",
        PluginManifest = "plugin_manifest",
        PluginsCache = "plugins_cache",
        Sessions = "sessions",
        SkillsFolder = "skills_folder",
        SystemSkills = "system_skills",
    }
}
