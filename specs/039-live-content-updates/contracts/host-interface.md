# Contract: Host Interface 0.3.16

- **Event `content.changed`**, number 10, for plugins only. Needs the capability `follow-content`, for which the manifest asks, and which the owner grants.
- **Data**: `changes`, 1 to 50 of them; `part` and `parts`, from 1. Each change has `change` (`published`, `changed`, `removed`), `kind`, `address` below the base address, and `former` if a changed item had another address. Data of an event stay within 16 KiB, so long addresses lead to more parts.
- **Order**: by kind, then address. All parts of one comparison go to a plugin one after the other.
- **When**: after visitors can see the change. Also within a minute after a scheduled item becomes visible, and after a start for what changed since the last time.
- **Phase `system`** (this event, `system.started`, `system.stopping`) allows `content.find` and `content.read` with `read-content`, for what visitors see at that moment. Before, it allowed neither. A removed item is not found.
- **Promises**: nothing hidden is named. Each change is told once; if the server ends in between, maybe twice. Several commits in short order may come as one. An item that appeared and disappeared in between is not told. A plugin that fails or is in quarantine is not told again. Each server of a site tells for itself.
- **Limits**: those of every event outside a request. Visitors and commits never wait for it.
- Modules for 0.3.15 run unchanged. A manifest that uses the event needs `^0.3.16`.
