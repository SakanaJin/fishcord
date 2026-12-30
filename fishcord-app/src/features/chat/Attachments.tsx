import { FileText } from "lucide-react";
import type { AttachmentDto, EmbedDto } from "@/api/types";
import { mediaUrl } from "@/lib/endpoints";
import { openExternal } from "@/lib/open-external";
import { useSettings } from "@/stores/settings";

const kb = (n: number) => (n >= 1_048_576 ? `${(n / 1_048_576).toFixed(1)} MB` : `${Math.max(1, Math.round(n / 1024))} KB`);

export function AttachmentView({ a }: { a: AttachmentDto }) {
  const apiBase = useSettings((s) => s.apiBase);
  const url = mediaUrl(apiBase, a.url);
  if (a.content_type.startsWith("image/")) {
    return (
      <a href={url} onClick={(e) => { e.preventDefault(); void openExternal(url); }} className="block w-fit">
        <img data-part="attachment-image" src={url} alt={a.filename} width={a.width ?? undefined} height={a.height ?? undefined}
          loading="lazy" className="max-h-80 max-w-md rounded-md object-contain" />
      </a>
    );
  }
  if (a.content_type.startsWith("video/")) return <video data-part="attachment-video" src={url} controls className="max-h-80 max-w-md rounded-md" />;
  if (a.content_type.startsWith("audio/")) return <audio data-part="attachment-audio" src={url} controls />;
  return (
    <a href={url} data-part="attachment-file" onClick={(e) => { e.preventDefault(); void openExternal(url); }}
      className="flex w-fit items-center gap-2 rounded-md border bg-card px-3 py-2 text-sm hover:bg-muted">
      <FileText className="h-5 w-5 text-muted-foreground" />
      <span>{a.filename}</span>
      <span className="text-xs text-muted-foreground">{kb(a.size_bytes)}</span>
    </a>
  );
}

/** A link preview card. The image is our own copy on the server, so viewing it never contacts the other site. */
export function EmbedView({ e }: { e: EmbedDto }) {
  const apiBase = useSettings((s) => s.apiBase);
  return (
    <a href={e.url} data-part="embed" onClick={(ev) => { ev.preventDefault(); void openExternal(e.url); }}
      className="grid max-w-md gap-1 rounded-md border-l-4 border-l-primary bg-card p-3 text-sm hover:bg-muted/60">
      {e.site_name && <span className="text-xs text-muted-foreground">{e.site_name}</span>}
      {e.title && <span className="font-semibold text-primary">{e.title}</span>}
      {e.description && <span className="line-clamp-3 text-muted-foreground">{e.description}</span>}
      {e.image_url && <img src={mediaUrl(apiBase, e.image_url)} alt="" loading="lazy" className="mt-1 max-h-60 rounded-md object-cover" />}
    </a>
  );
}
