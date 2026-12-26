(function () {
    'use strict';

    var ICON_PATH = /^(?:https:\/\/(?:app|viewer)\.diagrams\.net\/)?(img\/[\w\-./ ()&+,%]+\.(?:svg|png))$/i;
    var XLINK = 'http://www.w3.org/1999/xlink';

    var host = document.getElementById('diagram');
    var registry = window.mxStencilRegistry;
    var viewer = null;
    var draggable = false;
    var stencils = 'none';
    var images = Object.create(null);

    var send = function (message) {
        window.parent.postMessage(Object.assign({ source: 'drawio-frame' }, message), '*');
    };
    var reportHeight = function () {
        var root = document.documentElement;
        // A zoomed diagram scrolls sideways; without room for that scrollbar the frame would scroll down as well.
        var scrollbar = window.innerHeight - root.clientHeight;
        send({ type: 'height', height: Math.ceil(Math.max(root.getBoundingClientRect().height, host.scrollHeight)) + scrollbar });
    };

    // By default a click on the diagram sends it to viewer.diagrams.net in a new tab; the page enlarges it instead.
    if (window.GraphViewer) {
        window.GraphViewer.prototype.showLightbox = function () {
            send({ type: 'open' });
        };
    }

    // This frame cannot make requests, so icon libraries and icon images are asked from the page when first used.
    if (registry) {
        registry.loadStencil = function (file, callback) {
            if (stencils === 'none') {
                stencils = 'requested';
                send({ type: 'needs-stencils' });
            }
            if (callback) callback(null);
            return null;
        };
    }

    var installStencils = function (source) {
        stencils = 'loaded';
        var script = document.createElement('script');
        script.textContent = source;
        document.body.append(script);
        registry.packages = [];
        registry.filesLoaded = {};
        if (viewer && viewer.graph) viewer.graph.refresh();
    };

    var fillImages = function () {
        var wanted = [];
        host.querySelectorAll('image').forEach(function (image) {
            var href = image.getAttributeNS(XLINK, 'href') || image.getAttribute('href') || '';
            var match = ICON_PATH.exec(href);
            if (!match) return;
            var path = match[1];
            if (images[path]) {
                image.removeAttribute('href');
                image.setAttributeNS(XLINK, 'xlink:href', images[path]);
            } else if (!(path in images)) {
                images[path] = '';
                wanted.push(path);
            }
        });
        if (wanted.length > 0) send({ type: 'needs-images', paths: wanted });
    };

    var MAX_FIT_SCALE = 3;

    var fitToWindow = function () {
        var graph = viewer && viewer.graph;
        if (!graph) return;
        var bounds = graph.getGraphBounds();
        var scale = graph.view.scale;
        if (!bounds.width || !bounds.height) return;
        var top = graph.container.getBoundingClientRect().top + window.scrollY;
        var room = 2 * graph.border + 2;
        graph.zoomTo(
            Math.min(
                MAX_FIT_SCALE,
                (window.innerWidth - room) / (bounds.width / scale),
                (window.innerHeight - top - room) / (bounds.height / scale),
            ),
        );
        // The viewer's reset button returns to this state.
        graph.initialViewState = { translate: graph.view.translate.clone(), scale: graph.view.scale };
    };

    var dragToScroll = function () {
        var from = null;
        document.addEventListener('pointerdown', function (event) {
            if (event.button === 0 && event.pointerType === 'mouse' && viewer && viewer.graph.container.contains(event.target)) {
                from = { x: event.clientX, y: event.clientY };
            }
        }, true);
        document.addEventListener('pointermove', function (event) {
            if (!from || !(event.buttons & 1)) return;
            window.scrollBy(from.x - event.clientX, from.y - event.clientY);
            from = { x: event.clientX, y: event.clientY };
        }, true);
        document.addEventListener('pointerup', function () {
            from = null;
        }, true);
    };

    var render = function (xml, dark, fullscreen) {
        host.textContent = '';
        host.style.cssText = '';
        viewer = null;
        document.documentElement.style.colorScheme = dark ? 'dark' : 'light';
        var element = document.createElement('div');
        element.className = 'mxgraph';
        element.style.maxWidth = '100%';
        element.setAttribute(
            'data-mxgraph',
            JSON.stringify({
                xml: xml,
                nav: true,
                resize: true,
                center: true,
                'dark-mode': dark ? 'dark' : 'light',
                toolbar: 'pages zoom layers',
                'toolbar-nohide': true,
                lightbox: !fullscreen,
            }),
        );
        host.appendChild(element);
        try {
            window.GraphViewer.createViewerForElement(element, function (created) {
                viewer = created;
                if (viewer.graph) viewer.graph.addListener('size', reportHeight);
                if (fullscreen) {
                    // As wide as the zoomed diagram, so that all of it can be scrolled to, and centred while narrower.
                    // The viewer waits for an element with a width, so this can only follow the first drawing.
                    element.style.maxWidth = 'none';
                    host.style.cssText =
                        'width:max-content;max-width:none;margin:0 auto;cursor:grab;user-select:none;-webkit-user-select:none';
                    if (viewer.toolbar) {
                        // The viewer keeps setting the toolbar's width to the diagram's.
                        Object.assign(viewer.toolbar.style, { position: 'fixed', top: '0', left: '0', minWidth: '100%' });
                    }
                    fitToWindow();
                    if (!draggable) dragToScroll();
                    draggable = true;
                }
                send({ type: 'rendered' });
                reportHeight();
            });
        } catch {
            send({ type: 'error' });
        }
    };

    window.addEventListener('message', function (event) {
        if (event.source !== window.parent || !event.data) return;
        if (event.data.type === 'render') render(event.data.xml, event.data.dark, event.data.fullscreen);
        if (event.data.type === 'stencils') installStencils(event.data.script);
        if (event.data.type === 'images') {
            Object.assign(images, event.data.images);
            fillImages();
        }
    });

    // Keys pressed in this frame do not reach the page, which closes the full-screen view on Escape.
    window.addEventListener('keydown', function (event) {
        if (event.key === 'Escape') send({ type: 'escape' });
    });

    new ResizeObserver(reportHeight).observe(host);
    new MutationObserver(fillImages).observe(host, {
        subtree: true,
        childList: true,
        attributes: true,
        attributeFilter: ['href', 'xlink:href'],
    });
    send({ type: window.GraphViewer ? 'ready' : 'error' });
})();
