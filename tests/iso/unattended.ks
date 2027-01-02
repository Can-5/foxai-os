
# Test only: answers the installer's questions for an empty virtual disk.
lang tr_TR.UTF-8
keyboard --xlayouts=tr
timezone Europe/Istanbul --utc
ignoredisk --only-use=vda
clearpart --all --initlabel --drives=vda
autopart --type=btrfs
rootpw --lock
user --name=deneme --password=deneme --plaintext --groups=wheel
poweroff
# The page about Dynamic Island has no answer beforehand and would wait.
%pre
mkdir -p /run/foxai
printf 'ada=true\ngorunsun=true\npano=true\n' > /run/foxai/masaustu
%end
%post
mkdir -m 700 -p /root/.ssh
echo '@KEY@' > /root/.ssh/authorized_keys
restorecon -R /root/.ssh
systemctl enable sshd
sed -i 's/^GRUB_CMDLINE_LINUX="/&console=ttyS0 /' /etc/default/grub
%end
