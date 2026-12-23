-- nvim's colours, from the bar's theme {{theme}}.
--
-- ostrobar writes this file from theming/nvim.lua each time the theme changes. Edit that file, and not this one.
-- init.lua runs it when nvim starts, and the bar runs it in every open nvim when the theme changes. The colour scheme is the
-- one that the theme names in "desktop": { "nvim": … }.
vim.o.background = "{{scheme}}"
local ok = pcall(vim.cmd.colorscheme, "{{nvim}}")
if not ok then vim.notify("ostrobar: no colour scheme {{nvim}} (plugins/colorschemes.lua)", vim.log.levels.WARN) end
