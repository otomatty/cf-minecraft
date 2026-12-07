let id: string | undefined;

/**
 * A random id for the current isolate. The Durable Object and the `ChunkGen`
 * entrypoint share this module, so equal ids mean they ran in the same isolate.
 * Created on first use because Workers forbid randomness in global scope.
 */
export function isolateId(): string {
	return id ??= crypto.randomUUID();
}
