-- nvim in the bar's theme ({{theme}}), written by ostrobar/theming/apply.py from theming/nvim.lua:
-- edit that, not this. init.lua runs it at start; the bar runs it in every open nvim when the
-- theme changes. The colour scheme is the theme's own nvim one (its "desktop": { "nvim": … }).
vim.o.background = "{{scheme}}"
local ok = pcall(vim.cmd.colorscheme, "{{nvim}}")
if not ok then vim.notify("ostrobar: no colour scheme {{nvim}} (plugins/colorschemes.lua)", vim.log.levels.WARN) end
