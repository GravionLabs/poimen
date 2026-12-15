# The poimen console (TUI) with three demo agents: they work, one asks a permission that is
# answered, and all three end done. Rendered by `pnpm videos:console` (scripts/videos/console.sh),
# which starts a throwaway poimen-server first; run from the repository root.

Output site/public/videos/console.webm
Output site/public/videos/console.mp4
Output site/public/videos/console.gif

Require poimen

Set Shell bash
Set Width 1200
Set Height 700
Set FontSize 15
Set Padding 12
Set Framerate 24
Set TypingSpeed 80ms
Set Theme "Catppuccin Mocha"

# Starting the TUI is not part of the video. console-env.sh refuses to run without the temporary
# POIMEN_SOCKET, so the tape never reaches the user's server.
Hide
Type "bash scripts/videos/console-env.sh tui"
Enter
Wait+Screen@10s /demo-api/
Show

# The three agents work; api asks to run its tests (blocked).
Sleep 6s
# The focused pane is api: answer its question.
Type "y"
Enter
Sleep 3s

# Next terminals of the sidebar: docs is done, tests still works.
Ctrl+B
Down
Sleep 3s
Ctrl+B
Down
Sleep 6s

# Detach: everything keeps running until console-env.sh stops the server.
Ctrl+B
Type "d"
Sleep 1s
