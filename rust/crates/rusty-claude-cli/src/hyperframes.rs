//! Built-in HyperFrames skills, embedded in the binary and
//! materialized into ~/.claw/skills + ~/.claude/skills on first run
//! so every surface (CLI, GUI, other agents) sees them.

pub const BUILTIN_SKILLS: &[(&str, &str)] = &[
    ("hyperframes", include_str!("../../../commands/bundled/hyperframes/SKILL.md")),
    ("hyperframes-core", include_str!("../../../commands/bundled/hyperframes-core/SKILL.md")),
    ("hyperframes-animation", include_str!("../../../commands/bundled/hyperframes-animation/SKILL.md")),
    ("hyperframes-cli", include_str!("../../../commands/bundled/hyperframes-cli/SKILL.md")),
    ("hyperframes-creative", include_str!("../../../commands/bundled/hyperframes-creative/SKILL.md")),
    ("hyperframes-media", include_str!("../../../commands/bundled/hyperframes-media/SKILL.md")),
    ("hyperframes-registry", include_str!("../../../commands/bundled/hyperframes-registry/SKILL.md")),
    ("faceless-explainer", include_str!("../../../commands/bundled/faceless-explainer/SKILL.md")),
    ("general-video", include_str!("../../../commands/bundled/general-video/SKILL.md")),
    ("motion-graphics", include_str!("../../../commands/bundled/motion-graphics/SKILL.md")),
    ("product-launch-video", include_str!("../../../commands/bundled/product-launch-video/SKILL.md")),
    ("website-to-video", include_str!("../../../commands/bundled/website-to-video/SKILL.md")),
];

/// Install any missing built-in skill; never overwrite user edits.
pub fn ensure_builtin_skills() {
    let Ok(home) = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")) else {
        return;
    };
    for root in [".claw", ".claude"] {
        for (name, body) in BUILTIN_SKILLS {
            let dir = std::path::Path::new(&home)
                .join(root)
                .join("skills")
                .join(name);
            let file = dir.join("SKILL.md");
            if !file.exists() {
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::fs::write(&file, body);
            }
        }
    }
}
