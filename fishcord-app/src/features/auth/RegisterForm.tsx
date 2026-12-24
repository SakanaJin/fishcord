import { useState } from "react";
import { Field, FormMessage } from "@/components/field";
import { Button } from "@/components/ui/button";
import { useSubmit } from "@/lib/use-submit";
import { useSession } from "@/stores/session";

const FIELDS = ["username", "display_name", "email", "token", "password"];

export function RegisterForm() {
  const register = useSession((s) => s.register);
  const [form, setForm] = useState({ username: "", display_name: "", email: "", token: "", password: "", confirm: "" });
  const set = (key: keyof typeof form) => (e: React.ChangeEvent<HTMLInputElement>) =>
    setForm((f) => ({ ...f, [key]: e.target.value }));

  const mismatch = form.confirm !== "" && form.confirm !== form.password;
  const { run, pending, fieldErrors, formMessage } = useSubmit(async () => {
    await register({
      username: form.username.trim(),
      display_name: form.display_name.trim() || undefined,
      email: form.email.trim(),
      token: form.token.trim(),
      password: form.password,
    });
  });

  return (
    <form
      data-part="register-form"
      className="grid gap-4"
      onSubmit={(e) => {
        e.preventDefault();
        if (!mismatch) void run();
      }}
    >
      <FormMessage>{formMessage(FIELDS)}</FormMessage>
      <Field name="token" label="Invite token" required value={form.token} onChange={set("token")}
        hint="The registration token the server owner generated for your email." errors={fieldErrors("token")} />
      <Field name="email" label="Email" type="email" autoComplete="email" required value={form.email}
        onChange={set("email")} errors={fieldErrors("email")} />
      <Field name="username" label="Username" autoComplete="username" required value={form.username}
        onChange={set("username")} hint="2-32 characters: letters, digits, _ . -" errors={fieldErrors("username")} />
      <Field name="display_name" label="Display name (optional)" value={form.display_name}
        onChange={set("display_name")} errors={fieldErrors("display_name")} />
      <Field name="password" label="Password" type="password" autoComplete="new-password" required minLength={8}
        value={form.password} onChange={set("password")} hint="At least 8 characters." errors={fieldErrors("password")} />
      <Field name="confirm" label="Confirm password" type="password" autoComplete="new-password" required
        value={form.confirm} onChange={set("confirm")} errors={mismatch ? ["Passwords don't match."] : []} />
      <Button type="submit" disabled={pending || mismatch}>
        {pending ? "Creating account…" : "Create account"}
      </Button>
    </form>
  );
}
