// SPDX-License-Identifier: MIT

#include "ArchVizLightWatch.h"

#include "Engine/World.h"
#include "SceneInterface.h"
#include "SceneManagement.h"
#include "SceneView.h"

namespace ArchViz
{
	void FLightWatch::SetupView(FSceneViewFamily& Family, FSceneView& View)
	{
		if (View.State && Family.Scene && Family.Scene->GetWorld() == World.Get())
		{
			Lum = View.State->GetLastAverageSceneLuminance();
			Exp = View.State->GetLastEyeAdaptationExposure();
		}
	}
}
