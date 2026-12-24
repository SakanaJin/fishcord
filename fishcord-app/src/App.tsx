import { useEffect } from "react";
import { Button } from "@/components/ui/button";
import { AuthScreen } from "@/features/auth/AuthScreen";
import { AppShell } from "@/features/shell/AppShell";
import { useSession } from "@/stores/session";
import { useThemeEffects } from "@/themes/use-themes";

export default function App() {
  const status = useSession((s) => s.status);
  useThemeEffects();
  useEffect(() => {
    void useSession.getState().boot();
  }, []);

  switch (status) {
    case "booting":
      return <div data-part="splash" className="flex h-full items-center justify-center text-sm text-muted-foreground">Loading…</div>;
    case "unreachable":
      return (
        <div data-part="unreachable" className="flex h-full flex-col items-center justify-center gap-3 p-6 text-center">
          <p>Can't reach the server.</p>
          <div className="flex gap-2">
            <Button onClick={() => { useSession.setState({ status: "booting" }); void useSession.getState().boot(); }}>
              Try again
            </Button>
            <Button variant="outline" onClick={() => useSession.setState({ status: "signedOut" })}>
              Change server
            </Button>
          </div>
        </div>
      );
    case "signedOut":
      return <AuthScreen />;
    case "signedIn":
      return <AppShell />;
  }
}
