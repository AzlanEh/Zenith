import { openUrl } from "@tauri-apps/plugin-opener";
import { Bug } from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "../../services/api";
import type { SystemInfo } from "../../types";
import { logger } from "../../utils/logger";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from "../ui/dialog";

const REPORT_ISSUE_URL =
  "https://github.com/AzlanEh/Zenith/issues/new?template=bug_report.yml";

export function ReportIssueDialog() {
  const [open, setOpen] = useState(false);
  const [title, setTitle] = useState("");
  const [body, setBody] = useState("");
  const [systemInfo, setSystemInfo] = useState<SystemInfo | null>(null);

  useEffect(() => {
    if (!open) return;
    api
      .getSystemInfo()
      .then(setSystemInfo)
      .catch((err) => {
        logger.error("Failed to fetch system info:", err);
      });
  }, [open]);

  const handleSubmit = () => {
    if (!title.trim() || !body.trim()) return;
    const url = new URL(REPORT_ISSUE_URL);
    url.searchParams.set("title", title.trim());
    if (systemInfo) {
      url.searchParams.set("version", systemInfo.app_version);
      url.searchParams.set(
        "os",
        `${systemInfo.os} / ${systemInfo.desktop_environment}`,
      );
    }
    url.searchParams.set("description", body.trim());
    openUrl(url.toString());
    setTitle("");
    setBody("");
    setOpen(false);
  };

  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild>
        <button className="border border-border bg-background px-4 py-2 font-label text-xs uppercase tracking-widest text-muted-foreground hover:text-foreground hover:border-foreground transition-colors flex items-center gap-2">
          <Bug />
          Report an Issue
        </button>
      </DialogTrigger>
      <DialogContent className="rounded-none max-w-xl">
        <DialogHeader>
          <DialogTitle className="font-headline text-2xl">
            Report an Issue
          </DialogTitle>
          <DialogDescription className="font-body text-xs">
            Draft your report here — it opens a pre-filled issue on GitHub.
            Your version and system info are attached automatically.
          </DialogDescription>
        </DialogHeader>
        <div className="flex flex-col gap-4">
          <div className="flex flex-col gap-2">
            <label
              htmlFor="issue-title"
              className="font-label text-xs uppercase tracking-widest text-muted-foreground"
            >
              Title
            </label>
            <input
              id="issue-title"
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              placeholder="Short summary of the problem"
              className="bg-background border border-border text-foreground font-label p-3 text-sm focus:border-foreground focus:ring-0 outline-none"
            />
          </div>
          <div className="flex flex-col gap-2">
            <label
              htmlFor="issue-body"
              className="font-label text-xs uppercase tracking-widest text-muted-foreground"
            >
              Description
            </label>
            <textarea
              id="issue-body"
              value={body}
              onChange={(e) => setBody(e.target.value)}
              rows={6}
              placeholder="What happened? What did you expect? Steps to reproduce."
              className="bg-background border border-border text-foreground font-body p-3 text-sm focus:border-foreground focus:ring-0 outline-none resize-y"
            />
          </div>
          {systemInfo && (
            <div className="border border-border bg-muted/30 p-3 font-mono text-xs flex flex-wrap gap-x-4 gap-y-1 text-muted-foreground">
              <div>
                <span className="text-foreground font-semibold">OS:</span>{" "}
                {systemInfo.os}
              </div>
              <div>
                <span className="text-foreground font-semibold">DE:</span>{" "}
                {systemInfo.desktop_environment}
              </div>
              <div>
                <span className="text-foreground font-semibold">Version:</span>{" "}
                v{systemInfo.app_version}
              </div>
            </div>
          )}
        </div>
        <DialogFooter>
          <button
            onClick={() => setOpen(false)}
            className="border border-border px-6 py-2 font-label text-xs uppercase tracking-widest text-foreground hover:bg-secondary transition-colors"
          >
            Cancel
          </button>
          <button
            onClick={handleSubmit}
            disabled={!title.trim() || !body.trim()}
            className="border border-foreground bg-foreground text-background px-6 py-2 font-label text-xs uppercase tracking-widest hover:opacity-90 transition-opacity disabled:opacity-50"
          >
            Open in Browser
          </button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
