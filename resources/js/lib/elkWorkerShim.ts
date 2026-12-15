import ELKApi, { type ELK as ElkClient, type ELKConstructorArguments } from 'elkjs/lib/elk-api.js';
import elkWorkerUrl from 'elkjs/lib/elk-worker.min.js?url';

export default class ELK implements ElkClient {
    private readonly instance: ElkClient;

    constructor(args?: ELKConstructorArguments) {
        this.instance = new ELKApi({
            ...args,
            workerUrl: args?.workerUrl ?? elkWorkerUrl,
        });
    }

    layout: ElkClient['layout'] = (graph, layoutArgs) => this.instance.layout(graph, layoutArgs);
    knownLayoutAlgorithms: ElkClient['knownLayoutAlgorithms'] = () => this.instance.knownLayoutAlgorithms();
    knownLayoutOptions: ElkClient['knownLayoutOptions'] = () => this.instance.knownLayoutOptions();
    knownLayoutCategories: ElkClient['knownLayoutCategories'] = () => this.instance.knownLayoutCategories();
    terminateWorker: ElkClient['terminateWorker'] = () => this.instance.terminateWorker();
}
