# Ports and terminal resources

Read before you touch port tags, the remote marks of a tab, or the memory and CPU views of the sidebar.

- The tab head shows no port tag, only the tooltip lists ports.
- A remote tab names its machine once: the icon of the tab head, with no prefix on the label.
  Tooltip, window title, jump palette and notifications keep the name.
- A port of a remote machine has no link, because nothing forwards it.
- Ports open in the system browser; `openPort` is the place to change once the app has a browser pane.
- Memory and CPU values are plain text; one activity button per terminal row and one in the card header open the details, so the values need no tab stop.
- The commands route by the qualified terminal id, so a remote terminal asks its machine's server.
  An `unknown_method` answer (older server) turns the value into plain text for good; a failed peak request keeps the process list.
