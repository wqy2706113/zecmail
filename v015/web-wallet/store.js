/* The document persists ciphertext only. Refuse a stale writer from another
   tab before any signed transaction can leave this browser. */
'use strict';
const WalletStorage=(()=>{
  let opening;
  function db(){
    if(!opening)opening=new Promise((resolve,reject)=>{
      const request=indexedDB.open('ZecMail-WebWallet-1',1);
      request.onupgradeneeded=()=>request.result.createObjectStore('wallets',{keyPath:'id'});
      request.onsuccess=()=>resolve(request.result);
      request.onerror=request.onblocked=()=>reject(Error('STORAGE'));
    });
    return opening;
  }
  async function read(key){
    const database=await db();
    return await new Promise((resolve,reject)=>{
      const store=database.transaction('wallets').objectStore('wallets');
      const req=key?store.get(key):store.getAllKeys();
      req.onsuccess=()=>resolve(req.result);
      req.onerror=()=>reject(Error('STORAGE'));
    });
  }
  async function store(record,expected){
    const database=await db();
    return await new Promise((resolve,reject)=>{
      let reason='STORAGE',tx;
      try{tx=database.transaction('wallets','readwrite',{durability:'strict'});}
      catch(_){tx=database.transaction('wallets','readwrite');}
      tx.oncomplete=()=>resolve();
      tx.onabort=()=>reject(Error(reason));
      const vaults=tx.objectStore('wallets'),old=vaults.get(record.id);
      old.onsuccess=()=>{
        if((old.result?.iv??null)!==expected){
          reason=expected===null?'DUPLICATE':'CONFLICT';tx.abort();return;
        }
        vaults.put(record);
      };
    });
  }
  return Object.freeze({read,store});
})();
