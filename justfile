# List the recipes
default:
    @just --list

# Install the akashic binary into ~/.cargo/bin and the Claude skill into ~/.claude/skills
install:
    cargo install --path . --locked
    mkdir -p ~/.claude/skills/akashic
    cp skills/akashic/SKILL.md ~/.claude/skills/akashic/SKILL.md
