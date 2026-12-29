import { ArrowLeft } from "lucide-react";
import { AtlasBadge, Button, DialogDescription, DialogTitle, Icon } from "@tryatlas/design";
import { cn } from "@/lib/utils";

/** One screen of the sign-in dialog: what it is about, its content, and the
 *  ways on from it. */
export function ConnectScreen({
  title = "Sign in to Atlas",
  description,
  step = null,
  footer,
  children,
}: {
  title?: string;
  description: string;
  /** Which of the three steps this is: choose, check, approve. */
  step?: 1 | 2 | 3 | null;
  footer: React.ReactNode;
  children: React.ReactNode;
}) {
  return (
    <>
      <div className="flex items-center gap-2.5 border-b border-border px-4 py-3">
        <AtlasBadge />
        <div className="min-w-0 flex-1">
          <DialogTitle>{title}</DialogTitle>
          <DialogDescription className="mt-0.5">{description}</DialogDescription>
        </div>
        {step && <StepMarks step={step} />}
      </div>
      <div className="p-4">{children}</div>
      <div className="flex items-center justify-end gap-2 border-t border-border px-4 py-2.5">
        {footer}
      </div>
    </>
  );
}

/** Where the sign-in is, of its three steps: choose, check, approve. */
function StepMarks({ step }: { step: number }) {
  return (
    <div className="flex gap-1" aria-hidden="true">
      {[1, 2, 3].map((n) => (
        <span
          key={n}
          className={cn(
            "h-0.5 w-4 rounded-full",
            n <= step ? "bg-foreground" : "bg-element-active",
          )}
        />
      ))}
    </div>
  );
}

/** Back to the choice of server, from a screen that came of it. */
export function BackButton({ onBack }: { onBack: () => void }) {
  return (
    <Button variant="ghost" size="sm" className="mr-auto" onClick={onBack}>
      <Icon icon={ArrowLeft} size="sm" />
      Back
    </Button>
  );
}
