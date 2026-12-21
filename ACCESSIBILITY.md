# Accessibility

Everyone should be able to manage their servers, including people who use a keyboard only, a screen
reader, large text or their own colors. This page says what works today and what does not.

## What works

- **Keyboard.** Every action has a key, and the mouse is never needed. `?` lists the keys, and
  arrows, vim keys or both can be chosen in the settings.
- **Not only color.** Service, domain and ticket statuses are written as words next to the colored
  dot.
- **Colors.** There are five themes, one of them light. The Terminal theme uses the colors of your
  terminal, so a high-contrast palette set there applies to azc.
- **Text size.** azc uses the font and size of your terminal. Tables hide less important columns
  when there is little room, down to 80 columns.
- **Icons.** Settings → Icons replaces Nerd Font icons with plain Unicode.
- **Plain text output.** `azc services`, `azc services --json`, `azc auth` and `azc update` print
  ordinary lines without a full-screen interface.

## Known limits

- The dashboard redraws the whole screen and has not been tested with screen readers. Expect it to
  be hard to use with one. The commands above are the better choice, but they cover only a small
  part of azc.
- Secondary text has low contrast in some themes. By our calculation it is 2.8:1 in Tokyo Night and
  about 4.3–4.5:1 in the others, while WCAG AA asks for 4.5:1. The Terminal theme depends on your
  terminal.
- Loading indicators are animated, and this cannot be turned off.
- The recording in the README has no text version. The feature list below it covers the same screens.

## Report a barrier

[Open an accessibility report](https://github.com/imtrim/azc-rs/issues/new?template=accessibility.yml).
Tell us what you were trying to do and what got in the way. You do not have to explain why you need
it. azc is maintained by one person in their free time, so there is no promised date for a fix.

## For contributors

- Every new action needs a key and a line in the help.
- Do not show a state by color alone: add a word or a different symbol.
- Check new screens at 80 columns and in the Gruvbox Light and Terminal themes.
