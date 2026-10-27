import { AuthShell } from "@/components/auth-shell.tsx";
import { ForgotPasswordForm } from "./forgot-password-form.tsx";

export const metadata = { title: "Reset your password" };

export default function ForgotPasswordPage() {
  return (
    <AuthShell
      title="Reset your password"
      intro="Give us the address on your account and we will send a link to set a new password."
    >
      <ForgotPasswordForm />
    </AuthShell>
  );
}
