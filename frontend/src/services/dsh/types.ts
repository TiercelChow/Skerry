/** Presentation contracts. The dsh Host remains the only execution/history owner. */
export type ConnectionPhase = 'idle' | 'connecting' | 'ready' | 'reconnecting' | 'error'
export interface WorkbenchSession { id: string; title: string; updatedAt: number; running: boolean; cwd?: string; parentId?: string; child?: boolean }
export interface WorkbenchTool { id: string; name: string; status: 'running' | 'completed' | 'failed' | 'cancelled'; input?: unknown; output?: unknown; error?: string }
export interface WorkbenchArtifact { id: string; sessionId: string; title: string; path: string; mimeType?: string; eventSeq?: number; index?: number; url?: string; downloadUrl?: string }
export interface WorkbenchCitation { id: string; label: string; baseId?: string; documentId?: string; spanId?: string; versionId?: string; path?: string; lineStart?: number; lineEnd?: number; href?: string; text?: string }
export interface WorkbenchAttachment { id: string; kind: 'file' | 'image'; name: string; bytes?: number; mediaType?: string }
export interface WorkbenchMessage { attachments?: WorkbenchAttachment[]; id: string; role: 'user' | 'assistant' | 'notice'; text: string; streaming?: boolean; error?: string; tools: WorkbenchTool[]; artifacts: WorkbenchArtifact[]; citations: WorkbenchCitation[] }
export interface WorkbenchModel { id: string; label: string; providerId: string; modelId: string; available: boolean }
export interface WorkbenchSkill { name: string; description: string; path?: string }
export interface WorkbenchWorkspace { id: string; name: string; path?: string }
export interface ApprovalOption { id: string; label: string; description?: string }
export interface ApprovalInteraction { id: string; kind: 'approval'; sessionId?: string; title: string; description: string; details?: unknown; options: ApprovalOption[]; responding?: boolean; error?: string }
export interface QuestionItem { id: string; title: string; description?: string; multiple?: boolean; options: Array<{ id: string; label: string; description?: string }>; allowText: boolean }
export interface QuestionInteraction { id: string; kind: 'question'; sessionId?: string; title: string; questions: QuestionItem[]; responding?: boolean; error?: string }
export type WorkbenchInteraction = ApprovalInteraction | QuestionInteraction
export interface QueuedPrompt { id: string; text: string; destination?: string }
export interface WorkbenchState {
  connection: ConnectionPhase; error: string; notice: string; sessions: WorkbenchSession[]; sessionId: string | null; title: string;
  messages: WorkbenchMessage[]; running: boolean; sending: boolean; stopping: boolean; loadingHistory: boolean; hasOlder: boolean;
  models: WorkbenchModel[]; modelId: string | null; skills: WorkbenchSkill[]; workspaces: WorkbenchWorkspace[]; workspaceId: string | null;
  interactions: WorkbenchInteraction[]; queue: QueuedPrompt[]; artifacts: WorkbenchArtifact[]; citations: WorkbenchCitation[];
}
export interface SendWorkbenchMessage { onAccepted?: () => void; text: string; bases: Array<{ id: string; title: string }>; skill?: string; files?: File[] }
export interface QuestionAnswer { questionId: string; selections: string[]; text: string }
export interface WorkbenchController {
  state: WorkbenchState;
  connect(): Promise<void>; reconnect(): Promise<void>; selectSession(id: string): Promise<void>; newSession(): void;
  send(input: SendWorkbenchMessage): Promise<void>; stop(): Promise<void>; loadOlder(): Promise<void>;
  chooseModel(id: string): Promise<void>; chooseWorkspace(id: string): Promise<void>; renameSession(id: string, title: string): Promise<void>;
  answerApproval(id: string, optionId: string): Promise<void>; answerQuestions(id: string, answers: QuestionAnswer[]): Promise<void>;
  removeQueued(id: string): Promise<void>; searchSessions(query: string): Promise<WorkbenchSession[]>;
}
