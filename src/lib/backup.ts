// Backup and restore (Task 23): the backend's commands and events.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

/** A backup in the editor's folder. */
export interface BackupFile {
  name: string;
  path: string;
}

/** A user slot of a backup, with the name of its patch: bank 0–3 for A–D, number 1–8. */
export interface SlotName {
  bank: number;
  number: number;
  name: string;
}

export interface UserSlot {
  bank: number;
  number: number;
}

/** How far a backup or a restore has come. */
export interface TransferStep {
  done: number;
  total: number;
}

export const listBackups = () => invoke<BackupFile[]>("list_backups");
/** Backs up the 32 user patches into a new file; returns its path. */
export const backUp = (name: string) => invoke<string>("back_up", { name });
export const backupContents = (path: string) => invoke<SlotName[]>("backup_contents", { path });
/** Restores the chosen slots of a backup file, with pauses in milliseconds, checking each slot. */
export const restore = (path: string, slots: UserSlot[], messageGap: number, patchGap: number) =>
  invoke<void>("restore", { path, slots, messageGap, patchGap });
export const openBackupsFolder = () => invoke<void>("open_backups_folder");

/** Calls `handler` with each step of a backup or a restore. */
export const onTransferStep = (handler: (step: TransferStep) => void): Promise<UnlistenFn> =>
  listen<TransferStep>("transfer-step", (event) => handler(event.payload));

const two = (value: number) => String(value).padStart(2, "0");

/** A local date and time for a file name, which sorts by time. */
export function timestamp(date: Date): string {
  const day = `${date.getFullYear()}-${two(date.getMonth() + 1)}-${two(date.getDate())}`;
  const time = `${two(date.getHours())}-${two(date.getMinutes())}-${two(date.getSeconds())}`;
  return `${day} ${time}`;
}

/** The name of a backup made at `date`, local time. */
export const backupName = (date: Date) => `SH-201 backup ${timestamp(date)}`;
