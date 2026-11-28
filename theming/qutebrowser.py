# qutebrowser in the bar's theme ({{theme}}), written by ostrobar/theming/apply.py from
# theming/qutebrowser.py: edit that, not this. qutebrowser's config.py sources it (themeApps
# "qutebrowser"; the install helper adds the lines), and the bar runs :config-source in a running
# qutebrowser when the theme changes: live. Put a setting of your own after the lines that source
# this file to keep yours.
# pylint: skip-file

bg, dim, raised, high, border, select = "{{bg}}", "{{bg:dim}}", "{{bgRaised}}", "{{bgHigh}}", "{{border}}", "{{bgSelect}}"
text, soft, faint = "{{text}}", "{{textDim}}", "{{textFaint}}"
accent, on_accent, highlight = "{{accent}}", "{{textOnAccent}}", "{{highlight}}"
error, warning, good = "{{error}}", "{{warning}}", "{{success}}"

# web pages: light or dark like the theme (pages that offer both: at qutebrowser's next start), and
# behind a page without a colour
c.colors.webpage.preferred_color_scheme = "{{scheme}}"
c.colors.webpage.bg = bg

# the tab bar
c.colors.tabs.bar.bg = dim
c.colors.tabs.odd.bg = c.colors.tabs.even.bg = dim
c.colors.tabs.odd.fg = c.colors.tabs.even.fg = soft
c.colors.tabs.selected.odd.bg = c.colors.tabs.selected.even.bg = bg
c.colors.tabs.selected.odd.fg = c.colors.tabs.selected.even.fg = text
c.colors.tabs.pinned.odd.bg = c.colors.tabs.pinned.even.bg = raised
c.colors.tabs.pinned.odd.fg = c.colors.tabs.pinned.even.fg = text
c.colors.tabs.pinned.selected.odd.bg = c.colors.tabs.pinned.selected.even.bg = bg
c.colors.tabs.pinned.selected.odd.fg = c.colors.tabs.pinned.selected.even.fg = text
c.colors.tabs.indicator.start = accent
c.colors.tabs.indicator.stop = good
c.colors.tabs.indicator.error = error

# the status bar (its modes) and the address while loading
c.colors.statusbar.normal.bg = dim
c.colors.statusbar.normal.fg = text
c.colors.statusbar.insert.bg = good
c.colors.statusbar.insert.fg = on_accent
c.colors.statusbar.passthrough.bg = accent
c.colors.statusbar.passthrough.fg = on_accent
c.colors.statusbar.command.bg = dim
c.colors.statusbar.command.fg = text
c.colors.statusbar.caret.bg = highlight
c.colors.statusbar.caret.fg = on_accent
c.colors.statusbar.caret.selection.bg = highlight
c.colors.statusbar.caret.selection.fg = on_accent
c.colors.statusbar.private.bg = raised
c.colors.statusbar.private.fg = text
c.colors.statusbar.command.private.bg = raised
c.colors.statusbar.command.private.fg = text
c.colors.statusbar.progress.bg = accent
c.colors.statusbar.url.fg = text
c.colors.statusbar.url.hover.fg = accent
c.colors.statusbar.url.success.http.fg = soft
c.colors.statusbar.url.success.https.fg = good
c.colors.statusbar.url.warn.fg = warning
c.colors.statusbar.url.error.fg = error

# the completion list (:open, :set …)
c.colors.completion.fg = text
c.colors.completion.odd.bg = c.colors.completion.even.bg = bg
c.colors.completion.category.bg = raised
c.colors.completion.category.fg = accent
c.colors.completion.category.border.top = c.colors.completion.category.border.bottom = raised
c.colors.completion.item.selected.bg = select
c.colors.completion.item.selected.fg = text
c.colors.completion.item.selected.border.top = c.colors.completion.item.selected.border.bottom = select
c.colors.completion.item.selected.match.fg = warning
c.colors.completion.match.fg = accent
c.colors.completion.scrollbar.bg = bg
c.colors.completion.scrollbar.fg = border

# hints, key hints, prompts, messages, downloads, the right-click menu
c.colors.hints.bg = warning
c.colors.hints.fg = on_accent
c.colors.hints.match.fg = soft
c.hints.border = "1px solid " + border
c.colors.keyhint.bg = raised
c.colors.keyhint.fg = text
c.colors.keyhint.suffix.fg = accent
c.colors.prompts.bg = raised
c.colors.prompts.fg = text
c.colors.prompts.border = "1px solid " + border
c.colors.prompts.selected.bg = select
c.colors.prompts.selected.fg = text
c.colors.messages.info.bg = raised
c.colors.messages.info.fg = text
c.colors.messages.info.border = border
c.colors.messages.warning.bg = warning
c.colors.messages.warning.fg = on_accent
c.colors.messages.warning.border = warning
c.colors.messages.error.bg = error
c.colors.messages.error.fg = on_accent
c.colors.messages.error.border = error
c.colors.downloads.bar.bg = dim
c.colors.downloads.start.bg = accent
c.colors.downloads.start.fg = on_accent
c.colors.downloads.stop.bg = good
c.colors.downloads.stop.fg = on_accent
c.colors.downloads.error.bg = error
c.colors.downloads.error.fg = on_accent
c.colors.downloads.system.bg = c.colors.downloads.system.fg = "none"
c.colors.contextmenu.menu.bg = raised
c.colors.contextmenu.menu.fg = text
c.colors.contextmenu.selected.bg = select
c.colors.contextmenu.selected.fg = text
c.colors.contextmenu.disabled.bg = raised
c.colors.contextmenu.disabled.fg = faint

# the theme's monospace font for qutebrowser's own parts (not the pages)
c.fonts.default_family = "{{monoFont}}"
c.fonts.default_size = "{{fontSize}}pt"
