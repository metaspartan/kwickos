use crate::py::{env, env_or, home, join, tempdir};

#[derive(Clone)]
pub struct Paths {
    pub home: String,
    pub data: String,
    pub app: String,
    pub config: String,
    pub state_dir: String,
    pub apps: String,
    pub runtime: String,
    pub user_file: String,
    pub state_file: String,
    pub gnome_grabs: String,
    pub hypr_file: String,
    pub sway_file: String,
    pub kde_rc: String,
    pub data_home: String,
    pub data_dirs: Vec<String>,
}

impl Paths {
    pub fn from_env() -> Paths {
        let home = home();
        let data = env("KWICK_KEYS_DATA").unwrap_or_else(|| "/usr/share/kwick/keys".to_string());
        let app = env("KWICK_SETTINGS_APP").unwrap_or_else(|| "/usr/lib/kwick/kwick-settings-app".to_string());
        let config = env_or("XDG_CONFIG_HOME").unwrap_or_else(|| join(&home, ".config"));
        let state_dir = join(&env_or("XDG_STATE_HOME").unwrap_or_else(|| join(&join(&home, ".local"), "state")), "kwick");
        let data_home = env_or("XDG_DATA_HOME").unwrap_or_else(|| join(&join(&home, ".local"), "share"));
        let apps = join(&data_home, "applications");
        let runtime = env_or("XDG_RUNTIME_DIR").unwrap_or_else(tempdir);
        let data_dirs = env_or("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".to_string()).split(':').map(str::to_string).collect();
        Paths {
            user_file: join(&join(&config, "kwick"), "keys.json"),
            state_file: join(&state_dir, "keys-applied.json"),
            gnome_grabs: join(&join(&join(&config, "kwick"), "keys"), "gnome.json"),
            hypr_file: join(&join(&config, "hypr"), "kwick-keys.conf"),
            sway_file: join(&join(&config, "sway"), "kwick-keys.conf"),
            kde_rc: join(&config, "kglobalshortcutsrc"),
            home,
            data,
            app,
            config,
            state_dir,
            apps,
            runtime,
            data_home,
            data_dirs,
        }
    }

    pub fn stamp(&self, session: &str) -> String {
        join(&self.state_dir, &format!("keys-{session}.stamp"))
    }
}
