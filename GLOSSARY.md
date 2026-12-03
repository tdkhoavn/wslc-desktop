# WSLC Desktop

A Windows desktop app for managing containers that run under WSLC (Windows Subsystem for Linux Containers). It manages WSLC only: it is not a Docker or Podman client.

## Language

**WSLC**:
Microsoft's container runtime built into WSL on Windows, together with its `wslc` command-line tool.
_Avoid_: WSL Containers (as a product name in code), Docker

**Session**:
An isolated WSLC environment: a dedicated lightweight VM with its own storage, holding its own Images, Containers, Networks and Volumes. Nothing is shared between Sessions.
_Avoid_: VM, instance, environment, distro

**Default Session**:
The per-user Session that the `wslc` CLI creates automatically and uses when no Session is named. It is the only Session the app works with.
_Avoid_: CLI session, main session

**Session State**:
Whether a Session's VM is currently Running or Stopped. A Session starts when the user starts it (or when any `wslc` command needs it) and stops when it is terminated or WSL shuts down; its Images and Containers persist across stops.
_Avoid_: online/offline, idle

**Container**:
A Linux container living in a Session, created from an Image, which may be running or not.
_Avoid_: instance, app, box

**Image**:
A read-only template, stored in a Session, from which Containers are created; identified by repository:tag or ID.
_Avoid_: template, snapshot

**Published Port**:
A Container port that WSLC forwards to a port on the Windows host (bound to localhost by default).
_Avoid_: exposed port, port forward

**Container Logs**:
The accumulated stdout/stderr output of a Container's main process, as recorded by WSLC.
_Avoid_: console, output

**Terminal**:
An interactive process started inside a running Container (`wslc exec -it`, `sh` by default) and shown in the app. It ends when its process exits, when the user disconnects, or when the window is closed to the tray. It is separate from the Container's main process, so ending it never stops the Container.
_Avoid_: console, shell (the command may not be a shell), attach (attaching joins the main process instead)
