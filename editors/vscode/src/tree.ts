// The Previews view in Morpho's side bar: components, then their previews.

import * as vscode from 'vscode';

import { groupByComponent, PreviewInfo } from './model';
import { ServerState } from './server';

type Node =
  | { kind: 'message'; text: string; detail?: string }
  | { kind: 'component'; name: string; previews: PreviewInfo[] }
  | { kind: 'preview'; preview: PreviewInfo };

export class PreviewTree implements vscode.TreeDataProvider<Node> {
  private readonly changed = new vscode.EventEmitter<Node | undefined>();
  readonly onDidChangeTreeData = this.changed.event;
  private state: ServerState | undefined;
  private app: string | undefined;

  constructor(private readonly onFirstShow: () => void) {}

  update(app: string | undefined, state: ServerState | undefined): void {
    this.app = app;
    this.state = state;
    this.changed.fire(undefined);
  }

  getTreeItem(node: Node): vscode.TreeItem {
    switch (node.kind) {
      case 'message': {
        const item = new vscode.TreeItem(node.text);
        item.tooltip = node.detail;
        return item;
      }
      case 'component': {
        const item = new vscode.TreeItem(node.name, vscode.TreeItemCollapsibleState.Expanded);
        item.contextValue = 'component';
        item.iconPath = new vscode.ThemeIcon('symbol-class');
        item.description = `${node.previews.length} preview${node.previews.length === 1 ? '' : 's'}`;
        item.command = { command: 'morpho.openComponent', title: 'Open', arguments: [node.name] };
        return item;
      }
      case 'preview': {
        const p = node.preview;
        const item = new vscode.TreeItem(p.name);
        const details = [
          p.device,
          p.size ? `${p.size[0]}×${p.size[1]}` : null,
          p.dark === null ? null : p.dark ? 'dark' : 'light',
          p.look,
          p.font_scale === null ? null : `${Math.round(p.font_scale * 100)}%`,
        ].filter(Boolean);
        item.description = details.join(' · ');
        item.tooltip = `${p.function} — ${p.file}:${p.line}`;
        item.iconPath = new vscode.ThemeIcon('device-mobile');
        item.command = { command: 'morpho.revealSource', title: 'Go to source', arguments: [p.file, p.line] };
        return item;
      }
    }
  }

  getChildren(node?: Node): Node[] {
    if (node?.kind === 'component') return node.previews.map((preview) => ({ kind: 'preview', preview }));
    if (node) return [];
    this.onFirstShow();
    if (!this.app) return [{ kind: 'message', text: 'Open a file of a Morpho app to see its previews.' }];
    switch (this.state?.kind) {
      case undefined:
      case 'building':
        return [{ kind: 'message', text: `Building ${this.app}'s previews…` }];
      case 'failed':
        return [{ kind: 'message', text: 'The build failed: see the Morpho output.', detail: this.state.errors }];
      case 'ready': {
        const groups = groupByComponent(this.state.previews);
        if (groups.size === 0) {
          return [{ kind: 'message', text: `No #[preview] in ${this.app} yet.` }];
        }
        return [...groups].map(([name, previews]) => ({ kind: 'component', name, previews }));
      }
    }
  }
}
