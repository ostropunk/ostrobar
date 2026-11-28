-- Hyprland in the bar's theme ({{theme}}), written by ostrobar/theming/apply.py from
-- theming/hyprland.lua: edit that, not this. hyprland.lua runs it after its own colours, and the
-- bar runs it (hyprctl eval) when the theme changes.
-- Focused window: accent → highlight; others: border.
hl.config({
    general = {
        col = {
            active_border   = { colors = {"rgba({{accent:hex}}ff)", "rgba({{highlight:hex}}ff)"}, angle = 45 },
            inactive_border = "rgba({{border:hex}}cc)",
        },
    },
    group = {
        col = {
            border_active          = { colors = {"rgba({{accent:hex}}ff)", "rgba({{highlight:hex}}ff)"}, angle = 45 },
            border_inactive        = "rgba({{border:hex}}cc)",
            border_locked_active   = "rgba({{warning:hex}}ff)",
            border_locked_inactive = "rgba({{border:hex}}cc)",
        },
        groupbar = {
            font_family = "{{barFont}}",
            text_color = "rgba({{text:hex}}ff)",
            col = {
                active          = "rgba({{bgHigh:hex}}ff)",
                inactive        = "rgba({{bg:hex}}ff)",
                locked_active   = "rgba({{warning:hex}}66)",
                locked_inactive = "rgba({{bg:hex}}ff)",
            },
        },
    },
})
