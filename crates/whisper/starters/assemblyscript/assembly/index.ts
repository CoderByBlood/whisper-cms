// {{name}}: logs the path of each request.
import { RequestReceived, log } from "@whispercms/sdk";

// Logs the path of `request`. A line that the host does not write, as when the site does not
// grant the log, is nothing to stop for.
export function requestReceived(request: RequestReceived): void {
  log.info(request.path);
}
