import { useState, type FormEvent } from "react";
import { ArrowLeft, ArrowRight, Check, Plus, ScanLine, Trash2 } from "lucide-react";
import { errorMessage } from "../api/client";
import type { LibraryInput, LibraryKind } from "../api/types";
import { useAuth } from "../context/AuthContext";
import { AuthBackdrop } from "../components/AuthBackdrop";
import { LIBRARY_KINDS, LibraryFields, libraryKindMeta } from "../components/LibraryFields";
import { FormError, Spinner, cx } from "../components/ui";

const MIN_PASSWORD = 8;
const STEPS = ["Server", "Admin account", "Libraries"] as const;

interface LibraryDraft extends LibraryInput {
  /** Stable identity for React keys and field ids. */
  key: number;
}

let draftSeq = 0;

function newDraft(kind: LibraryKind): LibraryDraft {
  return { key: ++draftSeq, kind, name: libraryKindMeta(kind).defaultName, path: "" };
}

function Stepper({ step }: { step: number }) {
  return (
    <ol className="mb-7 flex items-center gap-2" aria-label="Setup progress">
      {STEPS.map((label, index) => {
        const done = index < step;
        const current = index === step;
        return (
          <li key={label} className="flex flex-1 items-center gap-2" aria-current={current ? "step" : undefined}>
            <span
              className={cx(
                "flex size-7 shrink-0 items-center justify-center rounded-full text-xs font-bold transition",
                done ? "bg-mint text-green" : current ? "bg-primary text-on-primary" : "bg-soft text-muted",
              )}
            >
              {done ? <Check className="size-4" aria-hidden /> : index + 1}
            </span>
            <span className={cx("hidden text-sm font-semibold sm:block", current ? "text-ink" : "text-muted")}>{label}</span>
            {index < STEPS.length - 1 && <span className={cx("h-px flex-1", done ? "bg-mint" : "bg-soft")} aria-hidden />}
          </li>
        );
      })}
    </ol>
  );
}

/** First-run wizard: name the server, create the admin, point at media folders, start the first scan. */
export function SetupPage() {
  const { setup } = useAuth();
  const [step, setStep] = useState(0);
  const [serverName, setServerName] = useState("Bopfin");
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [confirm, setConfirm] = useState("");
  const [libraries, setLibraries] = useState<LibraryDraft[]>(() => [newDraft("movies"), newDraft("tv"), newDraft("music")]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  /** Rows the user left without a folder are simply skipped. */
  const filled = libraries.filter((library) => library.path.trim() !== "");

  const validate = (): string | null => {
    if (step === 0 && !serverName.trim()) return "Give your server a name.";
    if (step === 1) {
      if (!username.trim()) return "Choose a username for the admin account.";
      if (password.length < MIN_PASSWORD) return `Use at least ${MIN_PASSWORD} characters for the password.`;
      if (password !== confirm) return "The two passwords don't match.";
    }
    return null;
  };

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    const problem = validate();
    setError(problem);
    if (problem) return;
    if (step < STEPS.length - 1) {
      setStep(step + 1);
      return;
    }
    setBusy(true);
    try {
      await setup({
        username: username.trim(),
        password,
        server_name: serverName.trim(),
        libraries: filled.map(({ name, kind, path }) => ({
          name: name.trim() || libraryKindMeta(kind).defaultName,
          kind,
          path: path.trim(),
        })),
      });
    } catch (cause) {
      setError(errorMessage(cause, "Setup failed."));
      setBusy(false);
    }
  };

  const updateLibrary = (key: number, value: LibraryInput) =>
    setLibraries((list) => list.map((library) => (library.key === key ? { ...library, ...value } : library)));

  return (
    <AuthBackdrop wide>
      <form onSubmit={(event) => void submit(event)} className="bg-card rounded-3xl border border-edge p-6 shadow-panel sm:p-9">
        <Stepper step={step} />

        {step === 0 && (
          <div className="animate-fade-in">
            <h1 className="font-display text-3xl text-ink">Welcome to Bopfin</h1>
            <p className="mt-2 text-[15px] leading-relaxed text-muted">
              A private cinema and an audiophile jukebox, served from your own machine. Three quick steps and your library is on screen.
            </p>
            <div className="mt-7">
              <label className="field-label" htmlFor="setup-server-name">
                Server name
              </label>
              <input id="setup-server-name" className="field py-3" value={serverName} onChange={(event) => setServerName(event.target.value)} placeholder="Home Cinema" maxLength={60} autoFocus />
              <p className="mt-2 text-xs text-muted">Shown on the sign-in screen and in the top bar.</p>
            </div>
          </div>
        )}

        {step === 1 && (
          <div className="animate-fade-in">
            <h1 className="font-display text-3xl text-ink">Create the admin account</h1>
            <p className="mt-2 text-[15px] leading-relaxed text-muted">This account manages libraries, users and transcoding. You can add family members later.</p>
            <div className="mt-7 space-y-4">
              <div>
                <label className="field-label" htmlFor="setup-username">
                  Username
                </label>
                <input id="setup-username" className="field py-3" value={username} onChange={(event) => setUsername(event.target.value)} autoComplete="username" autoCapitalize="none" spellCheck={false} autoFocus />
              </div>
              <div className="grid gap-4 sm:grid-cols-2">
                <div>
                  <label className="field-label" htmlFor="setup-password">
                    Password
                  </label>
                  <input id="setup-password" type="password" className="field py-3" value={password} onChange={(event) => setPassword(event.target.value)} autoComplete="new-password" />
                </div>
                <div>
                  <label className="field-label" htmlFor="setup-confirm">
                    Confirm password
                  </label>
                  <input id="setup-confirm" type="password" className="field py-3" value={confirm} onChange={(event) => setConfirm(event.target.value)} autoComplete="new-password" />
                </div>
              </div>
              <p className="text-xs text-muted">At least {MIN_PASSWORD} characters.</p>
            </div>
          </div>
        )}

        {step === 2 && (
          <div className="animate-fade-in">
            <h1 className="font-display text-3xl text-ink">Where is your media?</h1>
            <p className="mt-2 text-[15px] leading-relaxed text-muted">
              Pick the folders on this server that hold your movies, shows and music. Leave a folder empty to skip it — libraries can be added any time in Settings.
            </p>

            <div className="mt-6 space-y-4">
              {libraries.map((library) => (
                <div key={library.key} className="relative rounded-xl border border-edge bg-soft p-4">
                  <LibraryFields value={library} onChange={(value) => updateLibrary(library.key, value)} idPrefix={`setup-library-${library.key}`} browsable={false} />
                  {libraries.length > 1 && (
                    <button
                      type="button"
                      className="icon-btn absolute -top-3 -right-3 size-8 cursor-pointer border border-edge bg-soft hover:text-danger"
                      onClick={() => setLibraries((list) => list.filter((entry) => entry.key !== library.key))}
                      aria-label={`Remove the ${library.name || "unnamed"} library`}
                    >
                      <Trash2 className="size-3.5" aria-hidden />
                    </button>
                  )}
                </div>
              ))}
            </div>

            <div className="mt-4 flex flex-wrap gap-2">
              {LIBRARY_KINDS.map(({ id, label, icon: Icon }) => (
                <button key={id} type="button" className="btn btn-sm btn-outline cursor-pointer rounded-full" onClick={() => setLibraries((list) => [...list, newDraft(id)])}>
                  <Plus className="size-3.5" aria-hidden />
                  <Icon className="size-3.5" aria-hidden />
                  Another {label} folder
                </button>
              ))}
            </div>
          </div>
        )}

        <div className="mt-6">
          <FormError message={error} />
        </div>

        <div className="mt-7 flex items-center justify-between gap-3">
          {step > 0 ? (
            <button
              type="button"
              className="btn btn-outline cursor-pointer"
              disabled={busy}
              onClick={() => {
                setError(null);
                setStep(step - 1);
              }}
            >
              <ArrowLeft className="size-4" aria-hidden />
              Back
            </button>
          ) : (
            <span />
          )}
          <button type="submit" className="btn btn-lg btn-primary cursor-pointer" disabled={busy}>
            {busy ? <Spinner className="size-5" /> : step === STEPS.length - 1 ? <ScanLine className="size-5" aria-hidden /> : null}
            {step < STEPS.length - 1 ? "Continue" : filled.length > 0 ? `Finish & scan ${filled.length} ${filled.length === 1 ? "library" : "libraries"}` : "Finish without libraries"}
            {step < STEPS.length - 1 && <ArrowRight className="size-5" aria-hidden />}
          </button>
        </div>
      </form>
    </AuthBackdrop>
  );
}
