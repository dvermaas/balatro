# rl-step2: rl-step's state (critic, momentum, buffer) with the actor replaced by the mean of it18..it26; KL 0.002 a step, momentum 0.9
import sys,os,torch,json
sys.path.insert(0,'scripts/rl')
import nets as N
A,B='runs/_rl/ppo/rl-step/','runs/_rl/ppo/rl-step2/'
os.makedirs(B,exist_ok=True)
ck=torch.load(A+'ckpt.pt',map_location='cpu',weights_only=False)
m=N.net_from_state(ck['actor']); old={k:v.clone() for k,v in m.state_dict().items()}
N.read_weights(m,A+'weights/avg18-26.brlw')
sd=m.state_dict(); print('changed',sum(int((sd[k]!=old[k]).any()) for k in sd),'of',len(sd),'max',max(float((sd[k].float()-old[k].float()).abs().max()) for k in sd))
ck['actor']=sd; ck['cfg'].update(kl=0.002,beta=0.9,init='rl-step it26, actor = mean of it18-26')
print(ck['cfg'],ck['iter'])
N.export_weights(m,B+'chk.brlw',ck['schema_hash'],m.flat.emb.weight.shape[0],m.flat.pi.weight.shape[0])
torch.save(ck,B+'ckpt.pt')
