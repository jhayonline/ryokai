<!DOCTYPE html>
<html lang="en">
  <body style="font-family: Inter, Arial, sans-serif; color: #1c1917; line-height: 1.5;">
    <p>Hello {{ name | escape }},</p>
    <p>Confirm your email address to finish setting up your Ryokai account:</p>
    <p><a href="{{ link | escape }}">Confirm your email</a></p>
    <p style="color: #57534e; font-size: 14px;">
      The link works once and expires in 24 hours. If you did not create a Ryokai
      account, you can ignore this message.
    </p>
  </body>
</html>
