import { useState } from "react";
import { Field, FormMessage } from "@/components/field";
import { Button } from "@/components/ui/button";
import { useSubmit } from "@/lib/use-submit";
import { useSession } from "@/stores/session";

export function LoginForm() {
  const login = useSession((s) => s.login);
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const { run, pending, fieldErrors, formMessage } = useSubmit(() => login(email, password));

  return (
    <form
      data-part="login-form"
      className="grid gap-4"
      onSubmit={(e) => {
        e.preventDefault();
        void run();
      }}
    >
      <FormMessage>{formMessage(["email", "password"])}</FormMessage>
      <Field name="email" label="Email" type="email" autoComplete="email" required value={email}
        onChange={(e) => setEmail(e.target.value)} errors={fieldErrors("email")} />
      <Field name="password" label="Password" type="password" autoComplete="current-password" required value={password}
        onChange={(e) => setPassword(e.target.value)} errors={fieldErrors("password")} />
      <Button type="submit" disabled={pending}>
        {pending ? "Logging in…" : "Log in"}
      </Button>
    </form>
  );
}
