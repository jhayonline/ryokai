<!DOCTYPE html>
<html lang="en">
  <body style="font-family: Inter, Arial, sans-serif; color: #1c1917; line-height: 1.5;">
    <p>Hello,</p>
    <p>
      {{ inviter | escape }} invited you to the {{ workspace | escape }} workspace on
      Ryokai, as {{ role | escape }}. Choose a password to accept:
    </p>
    <p><a href="{{ link | escape }}">Accept the invitation</a></p>
    <p style="color: #57534e; font-size: 14px;">
      The link works once and expires in a week. Until you use it you have no access,
      so if you were not expecting this, ignore it and nothing changes.
    </p>
  </body>
</html>
