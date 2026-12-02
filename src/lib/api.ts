// Typed wrappers over the Rust commands in src-tauri/src/commands.rs.
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type ContainerState =
  | "created" | "running" | "paused" | "restarting" | "removing" | "exited" | "dead" | "unknown";

export interface PublishedPort {
  hostIp: string;
  hostPort: number;
  containerPort: number;
  protocol: string;
}

export interface Container {
  id: string;
  name: string;
  image: string;
  state: ContainerState;
  status: string;
  createdAt: string;
  ports: PublishedPort[];
}

export interface Image {
  id: string;
  repository: string;
  tag: string;
  size: string;
  createdSince: string;
  containers: number | null;
}

export interface Snapshot {
  containers: Container[];
  images: Image[];
}

export interface LogLine {
  source: "stdout" | "stderr";
  timestamp: string | null;
  text: string;
}

export interface RunSpec {
  image: string;
  name?: string;
  ports: string[];
  env: string[];
  volumes: string[];
  command: string[];
}

export interface CmdError {
  code: string | null;
  message: string;
}

export type Environment =
  | { status: "ok"; version: string }
  | { status: "notInstalled" }
  | { status: "tooOld"; version: string; minimum: string }
  | { status: "error"; message: string };

export type ContainerAction = "start" | "stop" | "restart" | "kill";

export function errorMessage(e: unknown): string {
  if (e && typeof e === "object" && "message" in e) return String((e as CmdError).message);
  return String(e);
}

export function imageRef(i: Image): string {
  return i.repository === "<none>" || i.tag === "<none>" ? i.id : `${i.repository}:${i.tag}`;
}

export const api = {
  environment: () => invoke<Environment>("environment"),
  snapshot: () => invoke<Snapshot>("snapshot"),
  containerAction: (id: string, action: ContainerAction) => invoke<void>("container_action", { id, action }),
  removeContainer: (id: string, force: boolean) => invoke<void>("remove_container", { id, force }),
  removeImage: (reference: string, force: boolean) => invoke<void>("remove_image", { reference, force }),
  inspect: (id: string) => invoke<unknown>("inspect", { id }),
  run: (spec: RunSpec) => invoke<string>("run_container", { spec }),
  openSettingsFile: () => invoke<void>("open_settings_file"),
  runWslUpdate: () => invoke<void>("run_wsl_update"),

  pull(reference: string, onLine: (l: LogLine) => void): Promise<void> {
    const ch = new Channel<LogLine>();
    ch.onmessage = onLine;
    return invoke<void>("pull_image", { reference, onLine: ch });
  },

  /** Follows a container's logs; resolves to a function that stops the stream. */
  async followLogs(id: string, timestamps: boolean, onLines: (ls: LogLine[]) => void): Promise<() => void> {
    const ch = new Channel<LogLine[]>();
    ch.onmessage = onLines;
    const stream = await invoke<number>("logs_start", { id, timestamps, onLines: ch });
    return () => void invoke("stream_stop", { stream });
  },

  /** Snapshots pushed by the Rust watcher whenever the Session changes. */
  onSnapshot(cb: (s: Snapshot | null, err: CmdError | null) => void): Promise<UnlistenFn> {
    return listen<{ Ok?: Snapshot; Err?: CmdError }>("snapshot", (e) => {
      cb(e.payload.Ok ?? null, e.payload.Err ?? null);
    });
  },
};
