import type { ComponentProps, ReactNode } from "react";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";

interface FieldProps extends Omit<ComponentProps<"input">, "id"> {
  name: string;
  label: string;
  errors?: string[];
  hint?: ReactNode;
}

/** A label, an input, and any error messages for it. */
export function Field({ name, label, errors = [], hint, ...input }: FieldProps) {
  return (
    <div data-part="field" className="grid gap-1.5">
      <Label htmlFor={name}>{label}</Label>
      <Input id={name} name={name} aria-invalid={errors.length > 0} {...input} />
      {hint && <p className="text-xs text-muted-foreground">{hint}</p>}
      {errors.map((e) => (
        <p key={e} role="alert" className="text-xs text-destructive">
          {e}
        </p>
      ))}
    </div>
  );
}

export function FormMessage({ children }: { children: ReactNode }) {
  if (!children) return null;
  return (
    <p data-part="form-error" role="alert" className="rounded-md border border-destructive/40 bg-destructive/10 px-3 py-2 text-sm text-destructive">
      {children}
    </p>
  );
}
