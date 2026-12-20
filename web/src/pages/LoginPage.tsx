import { useState, type FormEvent } from "react";
import { LogIn } from "lucide-react";
import { errorMessage } from "../api/client";
import { useAuth } from "../context/AuthContext";
import { AuthBackdrop } from "../components/AuthBackdrop";
import { FormError, Spinner } from "../components/ui";

export function LoginPage() {
  const { login, system } = useAuth();
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (!username.trim() || !password) return;
    setBusy(true);
    setError(null);
    try {
      await login(username.trim(), password);
    } catch (cause) {
      setError(errorMessage(cause, "Couldn't sign in."));
      setBusy(false);
    }
  };

  return (
    <AuthBackdrop>
      <form onSubmit={(event) => void submit(event)} className="bg-card rounded-3xl border border-edge p-7 shadow-panel sm:p-9">
        <h1 className="font-display text-3xl text-ink">Sign in</h1>
        <p className="mt-1.5 text-sm text-muted">
          to <span className="font-semibold text-ink">{system?.server_name ?? "Bopfin"}</span>
        </p>

        <div className="mt-7 space-y-4">
          <div>
            <label className="field-label" htmlFor="login-username">
              Username
            </label>
            <input
              id="login-username"
              className="field py-3"
              value={username}
              onChange={(event) => setUsername(event.target.value)}
              autoComplete="username"
              autoCapitalize="none"
              spellCheck={false}
              autoFocus
            />
          </div>
          <div>
            <label className="field-label" htmlFor="login-password">
              Password
            </label>
            <input
              id="login-password"
              type="password"
              className="field py-3"
              value={password}
              onChange={(event) => setPassword(event.target.value)}
              autoComplete="current-password"
            />
          </div>
          <FormError message={error} />
        </div>

        <button type="submit" className="btn btn-lg btn-primary mt-7 w-full cursor-pointer" disabled={busy || !username.trim() || !password}>
          {busy ? <Spinner className="size-5" /> : <LogIn className="size-5" aria-hidden />}
          Sign in
        </button>
      </form>
    </AuthBackdrop>
  );
}
