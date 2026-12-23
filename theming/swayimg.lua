-- swayimg's colours, from the bar's theme {{theme}}.
--
-- ostrobar writes this file from theming/swayimg.lua each time the theme changes. Edit that file, and not this one.
-- ~/.config/swayimg/init.lua runs it when swayimg starts. The colours are written as 0xAARRGGBB.
swayimg.text.font = "{{font}}"
swayimg.text.color = 0xff{{text:hex}}
swayimg.text.background = 0xb0{{bg:hex}}
swayimg.text.shadow = 0x00000000

swayimg.viewer.set_window_background(0xff{{bg:hex}})
swayimg.viewer.mark_color = 0xff{{accent:hex}}
swayimg.slideshow.mark_color = 0xff{{accent:hex}}

swayimg.gallery.window_color = 0xff{{bg:hex}}
swayimg.gallery.unselected_color = 0xff{{bgRaised:hex}}
swayimg.gallery.selected_color = 0xff{{bgHigh:hex}}
swayimg.gallery.border_color = 0xff{{accent:hex}}
swayimg.gallery.mark_color = 0xff{{accent:hex}}
