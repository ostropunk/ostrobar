-- Hyprland's colours, from the bar's theme {{theme}}.
--
-- ostrobar writes this file from theming/hyprland.lua each time the theme changes. Edit that file, and not this one.
-- hyprland.lua runs it after its own colours, and the bar runs it with `hyprctl eval` when the theme changes.
--
-- The border of the focused window goes from the accent colour to the highlight colour. Other windows have the border colour.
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
