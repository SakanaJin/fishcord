import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { LoginForm } from "./LoginForm";
import { RegisterForm } from "./RegisterForm";
import { ServerField } from "./ServerField";

export function AuthScreen() {
  return (
    <main data-part="auth-screen" className="flex min-h-full items-center justify-center p-6">
      <div data-part="auth-card" className="w-full max-w-sm rounded-lg border bg-card p-6 text-card-foreground shadow-sm">
        <h1 data-part="auth-title" className="mb-1 text-2xl font-semibold tracking-tight">
          fishcord
        </h1>
        <p className="mb-5 text-sm text-muted-foreground">A place for you and your friends.</p>
        <Tabs defaultValue="login" data-part="auth-tabs">
          <TabsList>
            <TabsTrigger value="login">Log in</TabsTrigger>
            <TabsTrigger value="register">Register</TabsTrigger>
          </TabsList>
          <TabsContent value="login">
            <LoginForm />
          </TabsContent>
          <TabsContent value="register">
            <RegisterForm />
          </TabsContent>
        </Tabs>
        <div className="mt-6 border-t pt-4">
          <ServerField />
        </div>
      </div>
    </main>
  );
}
