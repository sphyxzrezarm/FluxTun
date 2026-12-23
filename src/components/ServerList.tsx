import { AnimatePresence, motion } from "framer-motion";
import { ChevronDown, X } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { CountryFlag } from "./CountryFlag";
import { ConfirmDeleteModal } from "./ConfirmDeleteModal";
import { ActivityIcon, AutoRouteIcon, RefreshCwIcon } from "./Icons";
import { ProviderCard, ProviderLinks, SubscriptionSummary } from "./ProviderCard";
import { useServerMenu } from "./ServerMenu";
import { api } from "../lib/api";
import { AUTO_SERVER_ID, autoServerAvailable, autoServerNode, autoServerParts, bestAutoServer, isAutoServerId } from "../lib/autoServer";
import { displayName, formatPing, pingTone } from "../lib/format";
import { PingSparkline } from "./PingSparkline";
import { t } from "../lib/i18n";
import { useApp } from "../store/useApp";
import type { Language, ServerView, Subscription } from "../types";

const noPings: number[] = [];

const COLLAPSED_STORAGE_KEY = "fluxtun.subscriptions.collapsed";

function readCollapsedIds(): Set<string> {
  try {
    const raw = localStorage.getItem(COLLAPSED_STORAGE_KEY);
    if (!raw) return new Set();
    const parsed = JSON.parse(raw) as unknown;
    if (!Array.isArray(parsed)) return new Set();
    return new Set(parsed.filter((id): id is string => typeof id === "string" && id.length > 0));
  } catch {
    return new Set();
  }
}

function writeCollapsedIds(ids: Set<string>) {
  localStorage.setItem(COLLAPSED_STORAGE_KEY, JSON.stringify([...ids]));
}

export function ServerList() {
  const state = useApp((store) => store.state);
  const pinging = useApp((store) => store.pinging);
  const selectServer = useApp((store) => store.selectServer);
  const removeServer = useApp((store) => store.removeServer);
  const removeSubscription = useApp((store) => store.removeSubscription);
  const refreshSubscription = useApp((store) => store.refreshSubscription);
  const pingAll = useApp((store) => store.pingAll);
  const pingOne = useApp((store) => store.pingOne);
  const pingGroup = useApp((store) => store.pingGroup);
  const pingingGroups = useApp((store) => store.pingingGroups);
  const pushToast = useApp((store) => store.pushToast);
  const lang = state.settings.language;
  const tab = useApp((store) => store.tab);
  const [query, setQuery] = useState("");
  const [syncing, setSyncing] = useState(false);
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const [pendingDeleteSub, setPendingDeleteSub] = useState<Subscription | null>(null);
  const [collapsedSubs, setCollapsedSubs] = useState(() => readCollapsedIds());
  const toggleSubscriptionCollapsed = useCallback((id: string) => {
    setCollapsedSubs((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      writeCollapsedIds(next);
      return next;
    });
  }, []);
  useEffect(() => {
    setConfirmDeleteId(null);
    setPendingDeleteSub(null);
  }, [tab]);
  useEffect(() => {
    if (!confirmDeleteId) return;
    const timer = window.setTimeout(() => setConfirmDeleteId(null), 3000);
    return () => window.clearTimeout(timer);
  }, [confirmDeleteId]);
  const menu = useServerMenu();
  const needle = query.trim().toLowerCase();
  const matches = (server: ServerView) =>
    !needle || `${server.name} ${server.label} ${server.server}`.toLowerCase().includes(needle);
  const playable = state.servers.filter((server) => !server.info && !server.isDivider);
  const manual = playable.filter((server) => !server.subscriptionId && matches(server));
  const showAuto = autoServerAvailable(state.subscriptions, state.servers);
  const autoNeedle = needle;
  const autoVisible = showAuto && (!autoNeedle || `${t(lang, "autoServer")} ${t(lang, "autoServerHint")}`.toLowerCase().includes(autoNeedle));
  const autoSelected = isAutoServerId(state.settings.selectedServerId);
  const autoLive = autoSelected && (state.connection.status === "connected" || state.connection.status === "connecting");
  const autoBest = autoLive
    ? autoServerNode(state.servers, state.connection.serverId, true)
    : bestAutoServer(state.servers);
  const autoParts = autoBest
    ? autoServerParts(state.servers, autoBest.id, autoLive, lang, state.subscriptions)
    : null;
  async function refreshAll() {
    if (syncing) return;
    if (state.subscriptions.length === 0) {
      pushToast(t(lang, "noSubscriptions"));
      return;
    }
    setSyncing(true);
    try {
      for (const sub of state.subscriptions) {
        await api.refreshSubscription(sub.id);
      }
      pushToast(t(lang, "refreshedAll"));
    } catch (error) {
      pushToast(String(error));
    } finally {
      setSyncing(false);
    }
  }

  const groups = state.subscriptions
    .map((sub) => {
      const ordered = state.servers.filter((server) => server.subscriptionId === sub.id && (server.isDivider || !server.info));
      return { sub, servers: visibleRows(ordered, matches, needle) };
    })
    .filter((group) => group.servers.length > 0 || !needle);

  return (
    <>
      {menu.layer}
      <div className="flex items-center gap-2 px-4 pb-2">
        <input className="search flex-1" value={query} placeholder={t(lang, "search")} onChange={(event) => setQuery(event.target.value)} />
        <span className="icon-tip">
          <button type="button" className="sq-btn glass-pill !w-9 !h-9 !p-0" disabled={pinging} aria-label={t(lang, "pingAllTip")} onClick={() => void pingAll()}>
            <ActivityIcon className={pinging ? "icon-busy" : ""} width={18} height={18} />
          </button>
          <span className="bubble" role="tooltip">{t(lang, "pingAllTip")}</span>
        </span>
        <span className="icon-tip">
          <button type="button" className="sq-btn glass-pill !w-9 !h-9 !p-0" disabled={syncing} aria-label={t(lang, "refreshAllTip")} onClick={() => void refreshAll()}>
            <RefreshCwIcon className={syncing ? "icon-spin" : ""} width={18} height={18} />
          </button>
          <span className="bubble" role="tooltip">{t(lang, "refreshAllTip")}</span>
        </span>
      </div>
      <div className="list">
        {autoVisible ? (
          <button
            type="button"
            className={`auto-server-card glass${autoSelected ? " selected" : ""}`}
            onClick={() => void selectServer(AUTO_SERVER_ID)}
          >
            <span className="auto-server-icon" aria-hidden>
              <AutoRouteIcon width={18} height={18} />
            </span>
            <span className="min-w-0 flex-1">
              <span className="block truncate text-[14px] font-semibold leading-[1.35] tracking-[-0.01em]">{t(lang, "autoServer")}</span>
              {autoParts ? (
                <span className="auto-server-meta tabular-nums" style={{ color: "var(--muted)" }}>
                  <span className="min-w-0 truncate">{autoParts.name}</span>
                  <span className="shrink-0">·</span>
                  <span className="min-w-0 truncate">{autoParts.source}</span>
                  {autoParts.ping ? <span className="shrink-0">({autoParts.ping})</span> : null}
                </span>
              ) : (
                <span className="block truncate text-[12.5px] leading-[1.35] tracking-[-0.005em]" style={{ color: "var(--muted)" }}>
                  {t(lang, "autoServerHint")}
                </span>
              )}
            </span>
            {autoBest ? (
              <span className={`ping ${pingTone(autoBest.pingMs)}`}>{formatPing(autoBest.pingMs)}</span>
            ) : (
              <span className="ping none">—</span>
            )}
          </button>
        ) : null}
        {manual.length === 0 && groups.every((group) => group.servers.length === 0) && !autoVisible ? (
          <p className="px-2 text-sm" style={{ color: "var(--muted)" }}>{t(lang, "emptyServers")}</p>
        ) : null}
        {manual.length > 0 ? (
          <Group title={t(lang, "manual")} servers={manual} selectedId={state.settings.selectedServerId} confirmDeleteId={confirmDeleteId} setConfirmDeleteId={setConfirmDeleteId} onSelect={selectServer} onDelete={(id) => void removeServer(id)} onPing={(id) => void pingOne(id)} onPingGroup={() => void pingGroup("manual")} pingGroupBusy={pingingGroups.includes("manual")} pingGroupLabel={t(lang, "pingGroupTip")} onMenu={menu.open} pingLabel={t(lang, "pingServerTip")} deleteLabel={t(lang, "delete")} confirmLabel={t(lang, "confirmDelete")} />
        ) : null}
        {groups.map((group) => (
          <Group
            key={group.sub.id}
            title={group.sub.name}
            meta={group.sub.updatedAt}
            servers={group.servers}
            selectedId={state.settings.selectedServerId}
            confirmDeleteId={confirmDeleteId}
            setConfirmDeleteId={setConfirmDeleteId}
            onSelect={selectServer}
            onDelete={(id) => void removeServer(id)}
            onPing={(id) => void pingOne(id)}
            onPingGroup={() => void pingGroup(group.sub.id)}
            pingGroupBusy={pingingGroups.includes(group.sub.id)}
            pingGroupLabel={t(lang, "pingGroupTip")}
            onMenu={menu.open}
            onRefresh={() => void refreshSubscription(group.sub.id)}
            onDeleteGroup={() => setPendingDeleteSub(group.sub)}
            pingLabel={t(lang, "pingServerTip")}
            deleteLabel={t(lang, "delete")}
            confirmLabel={t(lang, "confirmDelete")}
            refreshLabel={t(lang, "refresh")}
            subscription={group.sub}
            lang={lang}
            collapsed={collapsedSubs.has(group.sub.id)}
            onToggleCollapse={() => toggleSubscriptionCollapsed(group.sub.id)}
          />
        ))}
      </div>
      <ConfirmDeleteModal
        name={pendingDeleteSub?.name ?? null}
        onCancel={() => setPendingDeleteSub(null)}
        onConfirm={() => {
          const id = pendingDeleteSub?.id;
          setPendingDeleteSub(null);
          if (id) void removeSubscription(id);
        }}
      />
    </>
  );
}

function Group({
  title,
  meta,
  servers,
  selectedId,
  confirmDeleteId,
  setConfirmDeleteId,
  onSelect,
  onDelete,
  onPing,
  onPingGroup,
  pingGroupBusy,
  pingGroupLabel,
  onMenu,
  onRefresh,
  onDeleteGroup,
  pingLabel,
  deleteLabel,
  confirmLabel,
  refreshLabel,
  subscription,
  lang,
  collapsed,
  onToggleCollapse,
}: {
  title: string;
  meta?: string;
  servers: ServerView[];
  selectedId: string | null;
  confirmDeleteId: string | null;
  setConfirmDeleteId: (id: string | null) => void;
  onSelect: (id: string) => void;
  onDelete: (id: string) => void;
  onPing: (id: string) => void;
  onPingGroup?: () => void;
  pingGroupBusy?: boolean;
  pingGroupLabel?: string;
  onMenu: (server: ServerView, x: number, y: number) => void;
  onRefresh?: () => void;
  onDeleteGroup?: () => void;
  pingLabel: string;
  deleteLabel: string;
  confirmLabel: string;
  refreshLabel?: string;
  subscription?: Subscription;
  lang?: Language;
  collapsed?: boolean;
  onToggleCollapse?: () => void;
}) {
  const accordion = Boolean(subscription && onToggleCollapse);
  const isCollapsed = accordion && Boolean(collapsed);
  const rows = (
    <GroupedCard>
      {servers.map((server) => (
        server.isDivider ? (
          <SectionDivider key={server.id} title={displayName(server.name)} />
        ) : (
          <ServerRow
            key={server.id}
            server={server}
            selected={server.id === selectedId}
            confirm={confirmDeleteId === server.id}
            onSelect={() => onSelect(server.id)}
            onPing={() => onPing(server.id)}
            onMenu={(x, y) => onMenu(server, x, y)}
            onDelete={server.subscriptionId ? undefined : () => {
              if (confirmDeleteId === server.id) {
                setConfirmDeleteId(null);
                onDelete(server.id);
              } else {
                setConfirmDeleteId(server.id);
              }
            }}
            pingLabel={pingLabel}
            deleteLabel={confirmDeleteId === server.id ? confirmLabel : deleteLabel}
          />
        )
      ))}
    </GroupedCard>
  );
  const head = (
    <div className="group-title">
      {accordion ? (
        <button
          type="button"
          className="group-title-toggle"
          aria-expanded={!isCollapsed}
          onClick={onToggleCollapse}
        >
          <ChevronDown className={`group-chevron${isCollapsed ? " group-chevron-collapsed" : ""}`} aria-hidden />
          <span className="min-w-0 truncate">{title}{meta ? ` · ${meta}` : ""}</span>
          <span className="sub-count-badge">{servers.filter((server) => !server.isDivider).length}</span>
        </button>
      ) : (
        <span className="truncate">{title}{meta ? ` · ${meta}` : ""}</span>
      )}
      <span className="group-actions">
        {subscription && lang ? <ProviderLinks sub={subscription} lang={lang} /> : null}
        {onPingGroup ? (
          <span className="icon-tip">
            <button
              type="button"
              className="icon-btn"
              disabled={pingGroupBusy}
              aria-label={pingGroupLabel}
              onClick={(event) => {
                event.stopPropagation();
                onPingGroup();
              }}
            >
              <ActivityIcon className={pingGroupBusy ? "icon-busy" : ""} width={15} height={15} />
            </button>
            <span className="bubble" role="tooltip">{pingGroupLabel}</span>
          </span>
        ) : null}
        {onRefresh ? (
          <button
            type="button"
            className="icon-btn"
            onClick={(event) => {
              event.stopPropagation();
              onRefresh();
            }}
          >
            {refreshLabel}
          </button>
        ) : null}
        {onDeleteGroup ? (
          <button
            type="button"
            className="icon-btn danger"
            onClick={(event) => {
              event.stopPropagation();
              onDeleteGroup();
            }}
          >
            {deleteLabel}
          </button>
        ) : null}
      </span>
    </div>
  );
  const body = (
    <>
      {subscription && lang ? <SubscriptionSummary sub={subscription} lang={lang} /> : null}
      {subscription && lang && !isCollapsed ? <ProviderCard sub={subscription} lang={lang} /> : null}
      {accordion ? (
        <AnimatePresence initial={false}>
          {!isCollapsed ? (
            <motion.div
              key={subscription!.id}
              className="sub-servers-motion"
              initial={{ height: 0, opacity: 0 }}
              animate={{ height: "auto", opacity: 1 }}
              exit={{ height: 0, opacity: 0 }}
              transition={{ duration: 0.22, ease: "easeOut" }}
            >
              {rows}
            </motion.div>
          ) : null}
        </AnimatePresence>
      ) : (
        rows
      )}
    </>
  );
  if (accordion) {
    return (
      <section className={`sub-accordion glass${isCollapsed ? " collapsed" : ""}`}>
        {head}
        {body}
      </section>
    );
  }
  return (
    <section className="space-y-2">
      {head}
      {body}
    </section>
  );
}

function GroupedCard({ children }: { children: React.ReactNode }) {
  return <div className="grouped-list rounded-[16px] overflow-hidden border">{children}</div>;
}

function visibleRows(servers: ServerView[], matches: (server: ServerView) => boolean, needle: string): ServerView[] {
  if (!needle) return servers;
  const visible: ServerView[] = [];
  for (let index = 0; index < servers.length; index += 1) {
    const server = servers[index];
    if (server.isDivider) {
      const follows = servers.slice(index + 1).findIndex((item) => item.isDivider);
      const section = servers.slice(index + 1, follows === -1 ? servers.length : index + 1 + follows);
      if (matches(server) || section.some((item) => !item.isDivider && matches(item))) visible.push(server);
      continue;
    }
    if (matches(server)) visible.push(server);
  }
  return visible;
}

function SectionDivider({ title }: { title: string }) {
  return (
    <div className="section-divider grouped-divider flex items-center gap-2 px-4 py-2 text-[11px] font-semibold uppercase tracking-[0.02em]">
      <span className="h-px flex-1 bg-current opacity-20" />
      <span className="shrink-0">{title}</span>
      <span className="h-px flex-1 bg-current opacity-20" />
    </div>
  );
}

function ServerRow({
  server,
  selected,
  onSelect,
  onPing,
  onMenu,
  onDelete,
  pingLabel,
  deleteLabel,
}: {
  server: ServerView;
  selected: boolean;
  confirm: boolean;
  onSelect: () => void;
  onPing: () => void;
  onMenu: (x: number, y: number) => void;
  onDelete?: () => void;
  pingLabel: string;
  deleteLabel: string;
}) {
  return (
    <div
      className={selected ? "server-row grouped selected" : "server-row grouped"}
      onContextMenu={(event) => {
        event.preventDefault();
        onMenu(event.clientX, event.clientY);
      }}
    >
      <button className="flex min-w-0 flex-1 items-center gap-3 text-left" onClick={onSelect}>
        <CountryFlag code={server.flag} />
        <span className="min-w-0">
          <span className="block truncate text-[14px] font-medium leading-[1.35] tracking-[-0.01em]">{displayName(server.name)}</span>
          <span className="block truncate text-[12.5px] leading-[1.35] tracking-[-0.005em]" style={{ color: "var(--muted)" }}>{server.label}</span>
        </span>
      </button>
      <PingBadge server={server} onPing={onPing} pingLabel={pingLabel} />
      {onDelete ? <button className="icon-btn danger shrink-0" onClick={onDelete}>{deleteLabel}</button> : null}
    </div>
  );
}

function PingBadge({ server, onPing, pingLabel }: { server: ServerView; onPing: () => void; pingLabel: string }) {
  const busy = useApp((store) => store.pingingIds.includes(server.id));
  const samples = useApp((store) => store.pingHistory[server.id] ?? noPings);
  const live = server.pingMs != null && server.pingMs > 0;
  return (
    <button className={`ping ${busy && !live ? "none" : pingTone(server.pingMs)}`} onClick={onPing} title={pingLabel}>
      <PingSparkline samples={samples} />
      {busy && !live ? (
        <i className="ping-spinner" />
      ) : live ? (
        formatPing(server.pingMs)
      ) : server.pingMs == null ? (
        "—"
      ) : (
        <X className="ping-x h-3.5 w-3.5 shrink-0" aria-label="timeout" />
      )}
    </button>
  );
}

export type { Subscription };
