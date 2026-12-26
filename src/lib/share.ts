/**
 * Hands exported files to the system share sheet on mobile.
 * Currently a no-op: no share plugin is bundled yet; exported files are
 * already saved in the app's export folder and reported in the UI.
 */
export async function canShareFiles(files: string[]): Promise<boolean> {
  void files
  return false
}

export async function shareFiles(files: string[], title?: string): Promise<void> {
  void files
  void title
}
