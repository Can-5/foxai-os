# The defaults of FoxAI OS come before Fedora's; the user's own files before both.
XDG_CONFIG_DIRS="/usr/share/foxai/xdg:${XDG_CONFIG_DIRS:-/etc/xdg}"
# The on-screen keyboard stays in memory all the time (130 MB measured). It is
# off unless there is a touch screen; System Settings can switch it on.
if ! grep -qs 'ID_INPUT_TOUCHSCREEN=1' /run/udev/data/c13:*; then
    XDG_CONFIG_DIRS="/usr/share/foxai/no-touch-xdg:$XDG_CONFIG_DIRS"
fi
export XDG_CONFIG_DIRS
