import init,{read} from 'cadkit-wasm';
let ready;
self.onmessage=async({data})=>{try{await(ready??=init());const doc=read(new Uint8Array(data.buffer));try{const svg=doc.toSvg({widthPx:1600});self.postMessage({id:data.id,svg});}finally{doc.free();}}catch(e){self.postMessage({id:data.id,error:e.message||String(e)});}};
