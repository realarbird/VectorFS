import type { IncomingMessage, Server, ServerResponse } from 'node:http';

export const CONTENT_SECURITY_POLICY: string;
export function resolveStaticPath(root: string, requestPath: string): string | undefined;
export function createAppServer(options?: {
  root?: string;
  handleMetar?: (req: IncomingMessage, res: ServerResponse) => Promise<void>;
}): Promise<Server>;
