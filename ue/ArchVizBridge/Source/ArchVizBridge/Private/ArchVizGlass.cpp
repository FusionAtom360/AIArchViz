// SPDX-License-Identifier: MIT
// Glass (T-557; spec 10.1, 12.4): a material with a transparency is drawn by
// the glass master material, translucent, with its reflections traced by
// Lumen.

#include "ArchVizLoadCommon.h"

#include "ArchVizRuntime.h"
#include "Components/PrimitiveComponent.h"
#include "Dom/JsonObject.h"
#include "Materials/MaterialInstanceDynamic.h"

namespace ArchViz
{
	bool ParseTransparency(const FJsonObject& Object, FMaterial& Out, FString& Error)
	{
		// Absent for an opaque material.
		const TSharedPtr<FJsonObject>* Glass = nullptr;
		if (!Object.TryGetObjectField(TEXT("transparency"), Glass))
		{
			return true;
		}
		const auto Thousandths = [&](const TCHAR* Field, float& Value) {
			double Number = 0;
			if (!(*Glass)->TryGetNumberField(Field, Number) || !(Number >= 0 && Number <= 1000))
			{
				return false;
			}
			Value = static_cast<float>(Number / 1000);
			return true;
		};
		const TArray<TSharedPtr<FJsonValue>>* Tint = nullptr;
		double Channels[3] = {};
		bool bRead = Thousandths(TEXT("opacity"), Out.Opacity) && Thousandths(TEXT("roughness"), Out.GlassRoughness) &&
			(*Glass)->TryGetArrayField(TEXT("tint"), Tint) && Tint->Num() == 3;
		for (int32 I = 0; bRead && I < 3; ++I)
		{
			bRead = (*Tint)[I]->TryGetNumber(Channels[I]) && Channels[I] >= 0 && Channels[I] <= 255;
		}
		if (!bRead)
		{
			Error = FString::Printf(TEXT("scene.json: the transparency of material '%s' is wrong"), *Out.Name);
			return false;
		}
		Out.Tint = FColor(static_cast<uint8>(Channels[0]), static_cast<uint8>(Channels[1]),
			static_cast<uint8>(Channels[2]));
		Out.bTransparent = true;
		return true;
	}

	UMaterialInstanceDynamic* MakeGlassInstance(UObject& Outer, const FMaterial& Material)
	{
		UMaterialInterface* Base =
			LoadObject<UMaterialInterface>(nullptr, TEXT("/ArchVizBridge/M_ArchVizGlass.M_ArchVizGlass"));
		if (!Base)
		{
			return nullptr;
		}
		UMaterialInstanceDynamic* Instance = UMaterialInstanceDynamic::Create(Base, &Outer);
		Instance->SetVectorParameterValue(TEXT("Tint"), FLinearColor::FromSRGBColor(Material.Tint));
		Instance->SetScalarParameterValue(TEXT("Roughness"), Material.GlassRoughness);
		Instance->SetScalarParameterValue(TEXT("Opacity"), Material.Opacity);
		Instance->SetScalarParameterValue(TEXT("Ior"), GlassIor);
		return Instance;
	}

	bool FMaterialSet::IsGlass(const FString& MaterialId) const
	{
		const FLook* Look = Looks.Find(MaterialId);
		return Look && Look->Material.bTransparent;
	}

	bool FMaterialSet::ApplyAt(UPrimitiveComponent& Component, int32 Section, const FString& MaterialId) const
	{
		const FLook* Look = Looks.Find(MaterialId);
		UMaterialInstanceDynamic* Instance = Look ? MakeInstance(Component, *Look) : nullptr;
		if (!Instance)
		{
			return false;
		}
		Component.SetMaterial(Section, Instance);
		return true;
	}

	bool FMaterialSet::ApplyToModel(UPrimitiveComponent& Component, int32 Section, const FString& MaterialId) const
	{
		if (!ApplyAt(Component, Section, MaterialId))
		{
			return false;
		}
		const FLook& Look = Looks.FindChecked(MaterialId);
		if (Look.bTextured && !Look.Material.bTransparent)
		{
			UMaterialInstanceDynamic* Instance = CastChecked<UMaterialInstanceDynamic>(Component.GetMaterial(Section));
			// One repeat per tile: the coordinates are in meters.
			const double Width = Look.Material.bHasTile ? Look.Material.TileWidthCm : DefaultTileCm;
			const double Height = Look.Material.bHasTile ? Look.Material.TileHeightCm : DefaultTileCm;
			Instance->SetScalarParameterValue(TEXT("UseMeshUV"), 1);
			Instance->SetScalarParameterValue(TEXT("MeshUvScaleU"), static_cast<float>(100 / Width));
			Instance->SetScalarParameterValue(TEXT("MeshUvScaleV"), static_cast<float>(100 / Height));
		}
		return true;
	}
}
