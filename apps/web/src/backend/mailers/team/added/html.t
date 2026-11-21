<!DOCTYPE html>
<html lang="en">
  <body style="font-family: Inter, Arial, sans-serif; color: #1c1917; line-height: 1.5;">
    <p>Hello {{ name | escape }},</p>
    <p>
      {{ inviter | escape }} added you to the {{ workspace | escape }} workspace on
      Ryokai, as {{ role | escape }}. It is in your workspace list now.
    </p>
    <p><a href="{{ link | escape }}">Open {{ workspace | escape }}</a></p>
  </body>
</html>
