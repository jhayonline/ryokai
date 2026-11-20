<!DOCTYPE html>
<html lang="en">
  <body style="font-family: Inter, Arial, sans-serif; color: #1c1917; line-height: 1.5;">
    <p>Hello {{ name | escape }},</p>
    <p>Someone asked to reset the password on your Ryokai account. Set a new one here:</p>
    <p><a href="{{ link | escape }}">Reset your password</a></p>
    <p style="color: #57534e; font-size: 14px;">
      The link works once and expires in an hour. Setting a new password signs out
      every device. If you did not ask for this, ignore this message: your password
      has not changed.
    </p>
  </body>
</html>
