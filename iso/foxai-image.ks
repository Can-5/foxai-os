# FoxAI OS installer: unpacks one image of the finished system instead of
# installing 1800 packages one by one. Language, disk, user and time zone are
# left out on purpose: the installer asks for them. No disk is touched without a
# choice.
graphical
# build.sh fills in the address and the checksum. The checksum is part of this
# medium, so another image than ours is refused wherever it comes from.
liveimg --url=@URL@ --checksum=@SUM@

%post --nochroot
# What was answered on the Dynamic Island page. Without a page, in text mode,
# the start board alone is on.
mkdir -p /mnt/sysroot/etc/foxai
[ -s /run/foxai/masaustu ] || { mkdir -p /run/foxai; echo pano=true > /run/foxai/masaustu; }
install -m 0644 /run/foxai/masaustu /mnt/sysroot/etc/foxai/masaustu
%end

%post
# The first-start assistant is for computers sold without a user.
if getent passwd | awk -F: "\$3 >= 1000 && \$3 < 60000 {found=1} END {exit !found}"; then
    touch /etc/plasma-setup-done
fi
# The package of the braille service makes this key once, which would be the same
# on every computer that got the same image.
[ ! -e /etc/brlapi.key ] || mcookie > /etc/brlapi.key
[ ! -d /etc/foxai ] || restorecon -R /etc/foxai
%end
